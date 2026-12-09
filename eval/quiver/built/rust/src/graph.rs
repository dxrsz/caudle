//! The in-memory property graph.
//!
//! Every change goes through a method here, so that the label and property
//! indexes stay current and so that a statement's changes can be undone:
//! while a transaction is open each change is written to a journal, and
//! `rollback` replays the journal backwards.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::schema::{Constraint, ConstraintKind};
use crate::textindex::TextIndex;
use crate::triggers::Trigger;
use crate::value::{Key, Path, Value, render_map};

pub type NodeId = u64;
pub type RelId = u64;
pub type Props = BTreeMap<String, Value>;

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub labels: BTreeSet<String>,
    pub props: Props,
    /// Relationships leaving / entering this node, in creation order.
    pub out: BTreeSet<RelId>,
    pub inc: BTreeSet<RelId>,
}

#[derive(Debug, Clone)]
pub struct Rel {
    pub typ: String,
    pub src: NodeId,
    pub dst: NodeId,
    pub props: Props,
}

/// A node or a relationship: something that has properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    Node(NodeId),
    Rel(RelId),
}

/// A property index: for nodes with `label`, value of `prop` -> nodes.
#[derive(Debug, Clone, Default)]
pub struct PropIndex {
    pub entries: BTreeMap<Key, BTreeSet<NodeId>>,
    /// Created by CREATE INDEX (rather than only backing a constraint).
    pub explicit: bool,
    /// Backs a unique constraint.
    pub for_constraint: bool,
}

impl PropIndex {
    pub fn len(&self) -> usize {
        self.entries.values().map(|s| s.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn insert(&mut self, v: &Value, id: NodeId) {
        self.entries.entry(Key(v.clone())).or_default().insert(id);
    }

    fn remove(&mut self, v: &Value, id: NodeId) {
        let k = Key(v.clone());
        if let Some(s) = self.entries.get_mut(&k) {
            s.remove(&id);
            if s.is_empty() {
                self.entries.remove(&k);
            }
        }
    }
}

/// One undoable change.
#[derive(Debug, Clone)]
enum Undo {
    CreatedNode(NodeId),
    CreatedRel(RelId),
    DeletedNode(NodeId, Node),
    DeletedRel(RelId, Rel),
    AddedLabel(NodeId, String),
    RemovedLabel(NodeId, String),
    SetProp(Entity, String, Option<Value>),
    CreatedIndex(String, String),
    DroppedIndex(String, String),
    CreatedTextIndex(String, String),
    DroppedTextIndex(String, String),
    CreatedConstraint(Constraint),
    DroppedConstraint(Constraint),
    AddedTrigger(String),
    DroppedTrigger(usize, Trigger),
    /// A trigger was replaced; this is the old one.
    ReplacedTrigger(Trigger),
    /// A relationship's type was changed; this is the old one.
    Retyped(RelId, String),
}

/// The changes of one or more statements, with the numbering before and
/// after them, in a form that can be reversed.
#[derive(Debug, Clone, Default)]
pub struct ChangeLog {
    undo: Vec<Undo>,
    before: (NodeId, RelId),
    after: (NodeId, RelId),
}

impl ChangeLog {
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty() && self.before == self.after
    }

    /// Appends the changes of a later log.
    pub fn extend(&mut self, later: ChangeLog) {
        if self.undo.is_empty() && self.before == self.after {
            *self = later;
            return;
        }
        self.undo.extend(later.undo);
        self.after = later.after;
    }
}

#[derive(Debug, Clone, Default)]
pub struct Graph {
    nodes: BTreeMap<NodeId, Node>,
    rels: BTreeMap<RelId, Rel>,
    /// Nodes carrying each label.
    by_label: HashMap<String, BTreeSet<NodeId>>,
    /// Property indexes, by (label, property).
    indexes: BTreeMap<(String, String), PropIndex>,
    /// Full-text indexes, by (label, property).
    text_indexes: BTreeMap<(String, String), TextIndex>,
    constraints: BTreeSet<Constraint>,
    /// Triggers, in the order they were created.
    triggers: Vec<Trigger>,
    next_node: NodeId,
    next_rel: RelId,
    journal: Journal,
    /// Where in the statement the changes being made now come from, and
    /// for each node changed by the current statement, the place of the
    /// latest change to it (so that a broken constraint can point there).
    origin: Option<usize>,
    origins: HashMap<NodeId, usize>,
}

/// Changes made inside open transactions, with a mark where each began.
/// Transactions nest: a statement runs inside a user's BEGIN ... COMMIT.
#[derive(Debug, Clone, Default)]
struct Journal {
    undo: Vec<Undo>,
    marks: Vec<Mark>,
}

#[derive(Debug, Clone, Copy)]
struct Mark {
    undo_len: usize,
    next_node: NodeId,
    next_rel: RelId,
}

impl Graph {
    pub fn new() -> Self {
        Graph { next_node: 1, next_rel: 1, ..Default::default() }
    }

    // ---- transactions --------------------------------------------------

    /// Starts recording changes so that they can be rolled back.
    /// Notes where the following changes come from in the statement.
    pub fn set_origin(&mut self, pos: Option<usize>) {
        self.origin = pos;
    }

    pub fn begin(&mut self) {
        self.origins.clear();
        self.origin = None;
        let mark = Mark { undo_len: self.journal.undo.len(), next_node: self.next_node, next_rel: self.next_rel };
        self.journal.marks.push(mark);
    }

    /// Keeps the changes made since the matching `begin` (they still belong
    /// to any enclosing transaction).
    pub fn commit(&mut self) {
        self.journal.marks.pop();
        if self.journal.marks.is_empty() {
            self.journal.undo.clear();
        }
    }

    /// Keeps the changes made since the matching (outermost) `begin` and
    /// hands them over, so that they can be undone later.
    pub fn commit_log(&mut self) -> ChangeLog {
        let Some(mark) = self.journal.marks.pop() else { return ChangeLog::default() };
        let undo = self.journal.undo.split_off(mark.undo_len);
        if self.journal.marks.is_empty() {
            self.journal.undo.clear();
        }
        ChangeLog { undo, before: (mark.next_node, mark.next_rel), after: (self.next_node, self.next_rel) }
    }

    /// Reverses the changes in `log` (numbering included) and returns the
    /// log that reverses this in turn.
    pub fn reverse(&mut self, log: ChangeLog) -> ChangeLog {
        self.begin();
        for u in log.undo.into_iter().rev() {
            self.undo(u);
        }
        self.next_node = log.before.0;
        self.next_rel = log.before.1;
        let mut inverse = self.commit_log();
        inverse.before = log.after;
        inverse.after = log.before;
        inverse
    }

    /// Undoes every change made since the matching `begin`.
    pub fn rollback(&mut self) {
        let Some(mark) = self.journal.marks.pop() else { return };
        let undo = self.journal.undo.split_off(mark.undo_len);
        let saved = std::mem::take(&mut self.journal.marks);
        for u in undo.into_iter().rev() {
            self.undo(u);
        }
        self.journal.undo.truncate(mark.undo_len);
        self.journal.marks = saved;
        self.next_node = mark.next_node;
        self.next_rel = mark.next_rel;
    }

    fn undo(&mut self, u: Undo) {
        match u {
            Undo::CreatedNode(id) => {
                self.delete_node(id);
            }
            Undo::CreatedRel(id) => {
                self.delete_rel(id);
            }
            Undo::DeletedNode(id, node) => {
                self.insert_node(id, node);
                self.record(Undo::CreatedNode(id));
            }
            Undo::DeletedRel(id, rel) => {
                self.insert_rel(id, rel);
                self.record(Undo::CreatedRel(id));
            }
            Undo::AddedLabel(id, l) => {
                self.remove_label(id, &l);
            }
            Undo::RemovedLabel(id, l) => {
                self.add_label(id, &l);
            }
            Undo::SetProp(e, k, old) => {
                self.set_prop(e, &k, old.unwrap_or(Value::Null));
            }
            Undo::CreatedIndex(l, p) => {
                self.drop_index(&l, &p);
            }
            Undo::DroppedIndex(l, p) => {
                self.create_index(&l, &p);
            }
            Undo::CreatedConstraint(c) => {
                self.drop_constraint(&c);
            }
            Undo::CreatedTextIndex(l, p) => {
                self.drop_text_index(&l, &p);
            }
            Undo::DroppedTextIndex(l, p) => {
                self.create_text_index(&l, &p);
            }
            Undo::DroppedConstraint(c) => {
                self.add_constraint(c);
            }
            Undo::AddedTrigger(name) => {
                self.drop_trigger(&name);
            }
            Undo::DroppedTrigger(pos, t) => {
                self.record(Undo::AddedTrigger(t.name.clone()));
                self.triggers.insert(pos, t);
            }
            Undo::ReplacedTrigger(t) => self.replace_trigger(t),
            Undo::Retyped(id, typ) => {
                self.set_rel_type(id, &typ);
            }
        }
    }

    fn record(&mut self, u: Undo) {
        if let Some(pos) = self.origin {
            let node = match &u {
                Undo::CreatedNode(id) | Undo::AddedLabel(id, _) | Undo::RemovedLabel(id, _) => Some(*id),
                Undo::SetProp(Entity::Node(id), _, _) => Some(*id),
                _ => None,
            };
            if let Some(id) = node {
                self.origins.insert(id, pos);
            }
        }
        if !self.journal.marks.is_empty() {
            self.journal.undo.push(u);
        }
    }

    /// Becomes a copy of `saved`, but keeps counting node and relationship
    /// numbers from where this graph had got to, so none is used again.
    pub fn restore_from(&mut self, saved: &Graph) {
        let (next_node, next_rel) = (self.next_node.max(saved.next_node), self.next_rel.max(saved.next_rel));
        *self = saved.clone();
        self.next_node = next_node;
        self.next_rel = next_rel;
    }

    /// A copy without the nodes `keep` refuses, or the relationships that
    /// touch them; numbering is kept.
    pub fn filtered(&self, keep: impl Fn(&Node) -> bool) -> Graph {
        let mut g = self.clone();
        g.journal = Journal::default();
        let gone: Vec<NodeId> = g.nodes.iter().filter(|(_, n)| !keep(n)).map(|(id, _)| *id).collect();
        for id in gone {
            let n = &g.nodes[&id];
            let rels: Vec<RelId> = n.out.iter().chain(n.inc.iter()).copied().collect();
            for r in rels {
                g.delete_rel(r);
            }
            g.delete_node(id);
        }
        g
    }

    // ---- reading -------------------------------------------------------

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub fn rel(&self, id: RelId) -> Option<&Rel> {
        self.rels.get(&id)
    }

    /// All node ids, in creation order.
    pub fn node_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.keys().copied()
    }

    /// All relationship ids, in creation order.
    pub fn rel_ids(&self) -> impl Iterator<Item = RelId> + '_ {
        self.rels.keys().copied()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn rel_count(&self) -> usize {
        self.rels.len()
    }

    pub fn props(&self, e: Entity) -> Option<&Props> {
        match e {
            Entity::Node(id) => self.nodes.get(&id).map(|n| &n.props),
            Entity::Rel(id) => self.rels.get(&id).map(|r| &r.props),
        }
    }

    /// Nodes with the label, in creation order.
    pub fn nodes_with_label(&self, label: &str) -> Vec<NodeId> {
        self.by_label.get(label).map(|s| s.iter().copied().collect()).unwrap_or_default()
    }

    pub fn label_count(&self, label: &str) -> usize {
        self.by_label.get(label).map_or(0, |s| s.len())
    }

    /// The index on (label, prop), if there is one.
    pub fn index(&self, label: &str, prop: &str) -> Option<&PropIndex> {
        self.indexes.get(&(label.to_string(), prop.to_string()))
    }

    pub fn indexes(&self) -> impl Iterator<Item = (&(String, String), &PropIndex)> {
        self.indexes.iter()
    }

    /// Nodes with `label` whose `prop` equals `v`, using an index; `None`
    /// if there is no such index.
    pub fn index_lookup(&self, label: &str, prop: &str, v: &Value) -> Option<Vec<NodeId>> {
        let idx = self.index(label, prop)?;
        Some(idx.entries.get(&Key(v.clone())).map(|s| s.iter().copied().collect()).unwrap_or_default())
    }

    // ---- changing ------------------------------------------------------

    pub fn create_node(&mut self, labels: BTreeSet<String>, props: Props) -> NodeId {
        let id = self.next_node;
        self.next_node += 1;
        self.insert_node(id, Node { labels, props, ..Default::default() });
        self.record(Undo::CreatedNode(id));
        id
    }

    pub fn create_rel(&mut self, typ: String, src: NodeId, dst: NodeId, props: Props) -> RelId {
        let id = self.next_rel;
        self.next_rel += 1;
        self.insert_rel(id, Rel { typ, src, dst, props });
        self.record(Undo::CreatedRel(id));
        id
    }

    /// Puts a node (without relationships) into the graph and its indexes.
    fn insert_node(&mut self, id: NodeId, mut node: Node) {
        node.out.clear();
        node.inc.clear();
        for l in &node.labels {
            self.by_label.entry(l.clone()).or_default().insert(id);
        }
        for ((label, prop), idx) in self.indexes.iter_mut() {
            if node.labels.contains(label)
                && let Some(v) = node.props.get(prop)
            {
                idx.insert(v, id);
            }
        }
        for ((label, prop), idx) in self.text_indexes.iter_mut() {
            if node.labels.contains(label)
                && let Some(v) = node.props.get(prop)
            {
                idx.insert(v, id);
            }
        }
        self.nodes.insert(id, node);
    }

    fn insert_rel(&mut self, id: RelId, rel: Rel) {
        self.nodes.get_mut(&rel.src).expect("source node exists").out.insert(id);
        self.nodes.get_mut(&rel.dst).expect("target node exists").inc.insert(id);
        self.rels.insert(id, rel);
    }

    pub fn delete_rel(&mut self, id: RelId) -> bool {
        let Some(r) = self.rels.remove(&id) else { return false };
        if let Some(n) = self.nodes.get_mut(&r.src) {
            n.out.remove(&id);
        }
        if let Some(n) = self.nodes.get_mut(&r.dst) {
            n.inc.remove(&id);
        }
        self.record(Undo::DeletedRel(id, r));
        true
    }

    /// Removes a node; it must have no relationships.
    pub fn delete_node(&mut self, id: NodeId) -> bool {
        let Some(n) = self.nodes.remove(&id) else { return false };
        debug_assert!(n.out.is_empty() && n.inc.is_empty());
        for l in &n.labels {
            if let Some(s) = self.by_label.get_mut(l) {
                s.remove(&id);
            }
        }
        for ((label, prop), idx) in self.indexes.iter_mut() {
            if n.labels.contains(label)
                && let Some(v) = n.props.get(prop)
            {
                idx.remove(v, id);
            }
        }
        for ((label, prop), idx) in self.text_indexes.iter_mut() {
            if n.labels.contains(label)
                && let Some(v) = n.props.get(prop)
            {
                idx.remove(v, id);
            }
        }
        self.record(Undo::DeletedNode(id, n));
        true
    }

    /// Adds a label; returns whether the node did not already have it.
    pub fn add_label(&mut self, id: NodeId, label: &str) -> bool {
        let Some(n) = self.nodes.get_mut(&id) else { return false };
        if !n.labels.insert(label.to_string()) {
            return false;
        }
        self.by_label.entry(label.to_string()).or_default().insert(id);
        for ((l, prop), idx) in self.indexes.iter_mut() {
            if l == label
                && let Some(v) = n.props.get(prop)
            {
                idx.insert(v, id);
            }
        }
        for ((l, prop), idx) in self.text_indexes.iter_mut() {
            if l == label
                && let Some(v) = n.props.get(prop)
            {
                idx.insert(v, id);
            }
        }
        self.record(Undo::AddedLabel(id, label.to_string()));
        true
    }

    /// Removes a label; returns whether the node had it.
    pub fn remove_label(&mut self, id: NodeId, label: &str) -> bool {
        let Some(n) = self.nodes.get_mut(&id) else { return false };
        if !n.labels.remove(label) {
            return false;
        }
        if let Some(s) = self.by_label.get_mut(label) {
            s.remove(&id);
        }
        for ((l, prop), idx) in self.indexes.iter_mut() {
            if l == label
                && let Some(v) = n.props.get(prop)
            {
                idx.remove(v, id);
            }
        }
        for ((l, prop), idx) in self.text_indexes.iter_mut() {
            if l == label
                && let Some(v) = n.props.get(prop)
            {
                idx.remove(v, id);
            }
        }
        self.record(Undo::RemovedLabel(id, label.to_string()));
        true
    }

    /// Sets a property (`null` removes it) and returns the old value.
    pub fn set_prop(&mut self, e: Entity, key: &str, v: Value) -> Option<Value> {
        let old = match e {
            Entity::Node(id) => {
                let n = self.nodes.get_mut(&id)?;
                let old = if v.is_null() { n.props.remove(key) } else { n.props.insert(key.to_string(), v.clone()) };
                for ((label, prop), idx) in self.indexes.iter_mut() {
                    if prop == key && n.labels.contains(label) {
                        if let Some(o) = &old {
                            idx.remove(o, id);
                        }
                        if !v.is_null() {
                            idx.insert(&v, id);
                        }
                    }
                }
                for ((label, prop), idx) in self.text_indexes.iter_mut() {
                    if prop == key && n.labels.contains(label) {
                        if let Some(o) = &old {
                            idx.remove(o, id);
                        }
                        if !v.is_null() {
                            idx.insert(&v, id);
                        }
                    }
                }
                old
            }
            Entity::Rel(id) => {
                let r = self.rels.get_mut(&id)?;
                if v.is_null() { r.props.remove(key) } else { r.props.insert(key.to_string(), v.clone()) }
            }
        };
        if old.is_some() || !v.is_null() {
            self.record(Undo::SetProp(e, key.to_string(), old.clone()));
        }
        old
    }

    /// Creates a full-text index and fills it; returns false if it exists.
    pub fn create_text_index(&mut self, label: &str, prop: &str) -> bool {
        let k = (label.to_string(), prop.to_string());
        if self.text_indexes.contains_key(&k) {
            return false;
        }
        let mut idx = TextIndex::default();
        for id in self.nodes_with_label(label) {
            if let Some(v) = self.nodes[&id].props.get(prop) {
                idx.insert(v, id);
            }
        }
        self.text_indexes.insert(k, idx);
        self.record(Undo::CreatedTextIndex(label.to_string(), prop.to_string()));
        true
    }

    pub fn drop_text_index(&mut self, label: &str, prop: &str) -> bool {
        if self.text_indexes.remove(&(label.to_string(), prop.to_string())).is_none() {
            return false;
        }
        self.record(Undo::DroppedTextIndex(label.to_string(), prop.to_string()));
        true
    }

    pub fn text_indexes(&self) -> impl Iterator<Item = (&(String, String), &TextIndex)> {
        self.text_indexes.iter()
    }

    /// Creates an index and fills it; returns false if it already exists.
    pub fn create_index(&mut self, label: &str, prop: &str) -> bool {
        if self.index(label, prop).is_some_and(|i| i.explicit) {
            return false;
        }
        self.attach_index(label, prop, true);
        self.record(Undo::CreatedIndex(label.to_string(), prop.to_string()));
        true
    }

    /// Drops an index; returns false if there was none.
    pub fn drop_index(&mut self, label: &str, prop: &str) -> bool {
        if !self.index(label, prop).is_some_and(|i| i.explicit) {
            return false;
        }
        self.detach_index(label, prop, true);
        self.record(Undo::DroppedIndex(label.to_string(), prop.to_string()));
        true
    }

    /// Makes sure an index exists, owned explicitly or by a constraint.
    fn attach_index(&mut self, label: &str, prop: &str, explicit: bool) {
        let k = (label.to_string(), prop.to_string());
        if !self.indexes.contains_key(&k) {
            let mut idx = PropIndex::default();
            for id in self.nodes_with_label(label) {
                if let Some(v) = self.nodes[&id].props.get(prop) {
                    idx.insert(v, id);
                }
            }
            self.indexes.insert(k.clone(), idx);
        }
        let idx = self.indexes.get_mut(&k).unwrap();
        if explicit {
            idx.explicit = true;
        } else {
            idx.for_constraint = true;
        }
    }

    /// Releases one owner of an index, removing it when none is left.
    fn detach_index(&mut self, label: &str, prop: &str, explicit: bool) {
        let k = (label.to_string(), prop.to_string());
        let Some(idx) = self.indexes.get_mut(&k) else { return };
        if explicit {
            idx.explicit = false;
        } else {
            idx.for_constraint = false;
        }
        if !idx.explicit && !idx.for_constraint {
            self.indexes.remove(&k);
        }
    }

    // ---- triggers ------------------------------------------------------

    pub fn triggers(&self) -> impl Iterator<Item = &Trigger> {
        self.triggers.iter()
    }

    /// Adds a trigger; returns false if one of that name exists.
    pub fn add_trigger(&mut self, t: Trigger) -> bool {
        if self.triggers.iter().any(|x| x.name == t.name) {
            return false;
        }
        self.record(Undo::AddedTrigger(t.name.clone()));
        self.triggers.push(t);
        true
    }

    /// Replaces the trigger of the same name, keeping its place.
    pub fn replace_trigger(&mut self, t: Trigger) {
        if let Some(pos) = self.triggers.iter().position(|x| x.name == t.name) {
            let old = std::mem::replace(&mut self.triggers[pos], t);
            self.record(Undo::ReplacedTrigger(old));
        }
    }

    /// Changes a relationship's type; returns the old one.
    pub fn set_rel_type(&mut self, id: RelId, typ: &str) -> Option<String> {
        let r = self.rels.get_mut(&id)?;
        let old = std::mem::replace(&mut r.typ, typ.to_string());
        self.record(Undo::Retyped(id, old.clone()));
        Some(old)
    }

    /// Whether the index on (label, prop) exists only because of a CREATE
    /// INDEX (rather than only for a constraint).
    pub fn index_is_explicit(&self, label: &str, prop: &str) -> bool {
        self.index(label, prop).is_some_and(|i| i.explicit)
    }

    pub fn drop_trigger(&mut self, name: &str) -> bool {
        let Some(pos) = self.triggers.iter().position(|t| t.name == name) else { return false };
        let t = self.triggers.remove(pos);
        self.record(Undo::DroppedTrigger(pos, t));
        true
    }

    // ---- constraints ---------------------------------------------------

    pub fn constraints(&self) -> impl Iterator<Item = &Constraint> {
        self.constraints.iter()
    }

    /// Adds a constraint (which the caller has checked the data meets);
    /// returns false if it already exists.
    pub fn add_constraint(&mut self, c: Constraint) -> bool {
        if self.constraints.contains(&c) {
            return false;
        }
        if c.kind == ConstraintKind::Unique {
            self.attach_index(&c.label, &c.prop, false);
        }
        self.constraints.insert(c.clone());
        self.record(Undo::CreatedConstraint(c));
        true
    }

    /// Removes a constraint; returns false if there was none.
    pub fn drop_constraint(&mut self, c: &Constraint) -> bool {
        if !self.constraints.remove(c) {
            return false;
        }
        if c.kind == ConstraintKind::Unique {
            self.detach_index(&c.label, &c.prop, false);
        }
        self.record(Undo::DroppedConstraint(c.clone()));
        true
    }

    /// Where in the statement the latest change to a node came from.
    pub fn origin_of(&self, id: NodeId) -> Option<usize> {
        self.origins.get(&id).copied()
    }

    /// Nodes created or changed since the innermost `begin`.
    pub fn touched_nodes(&self) -> BTreeSet<NodeId> {
        let mut out = BTreeSet::new();
        if let Some(m) = self.journal.marks.last() {
            for u in &self.journal.undo[m.undo_len..] {
                match u {
                    Undo::CreatedNode(id) | Undo::AddedLabel(id, _) => {
                        out.insert(*id);
                    }
                    Undo::SetProp(Entity::Node(id), _, _) => {
                        out.insert(*id);
                    }
                    _ => {}
                }
            }
        }
        out
    }

    // ---- integrity -----------------------------------------------------

    /// What the index on (label, prop) should hold, built from the nodes.
    pub fn expected_index(&self, label: &str, prop: &str) -> PropIndex {
        let mut idx = PropIndex::default();
        for id in self.nodes_with_label(label) {
            if let Some(v) = self.nodes[&id].props.get(prop) {
                idx.insert(v, id);
            }
        }
        idx
    }

    pub fn expected_text_index(&self, label: &str, prop: &str) -> TextIndex {
        let mut idx = TextIndex::default();
        for id in self.nodes_with_label(label) {
            if let Some(v) = self.nodes[&id].props.get(prop) {
                idx.insert(v, id);
            }
        }
        idx
    }

    /// Rebuilds every index from the nodes; returns those that were wrong,
    /// with whether each is a text index.
    pub fn rebuild_indexes(&mut self) -> Vec<(String, String, bool)> {
        let mut fixed = Vec::new();
        let keys: Vec<(String, String)> = self.indexes.keys().cloned().collect();
        for (l, p) in keys {
            let want = self.expected_index(&l, &p);
            let idx = self.indexes.get_mut(&(l.clone(), p.clone())).unwrap();
            if idx.entries != want.entries {
                idx.entries = want.entries;
                fixed.push((l, p, false));
            }
        }
        let keys: Vec<(String, String)> = self.text_indexes.keys().cloned().collect();
        for (l, p) in keys {
            let want = self.expected_text_index(&l, &p);
            let idx = self.text_indexes.get_mut(&(l.clone(), p.clone())).unwrap();
            if !idx.same_as(&want) {
                *idx = want;
                fixed.push((l, p, true));
            }
        }
        fixed
    }

    /// Damages the first index by removing its first entry.
    pub fn corrupt_index(&mut self) -> bool {
        let Some(idx) = self.indexes.values_mut().next() else { return false };
        let Some((k, ids)) = idx.entries.iter_mut().next() else { return false };
        let k = k.clone();
        let id = *ids.iter().next().unwrap();
        ids.remove(&id);
        if ids.is_empty() {
            idx.entries.remove(&k);
        }
        true
    }

    /// Damages the graph by removing the end node of the first relationship
    /// but not the relationship.
    pub fn corrupt_edge(&mut self) -> bool {
        let Some(r) = self.rels.values().next() else { return false };
        let dst = r.dst;
        let Some(n) = self.nodes.get_mut(&dst) else { return false };
        n.out.clear();
        n.inc.clear();
        self.delete_node(dst)
    }

    // ---- printing ------------------------------------------------------

    pub fn render_node(&self, id: NodeId, out: &mut String) {
        out.push_str(&format!("(n{}", id));
        if let Some(n) = self.nodes.get(&id) {
            for l in &n.labels {
                out.push(':');
                out.push_str(l);
            }
            if !n.props.is_empty() {
                out.push(' ');
                render_map(&n.props, self, out);
            }
        }
        out.push(')');
    }

    pub fn render_rel(&self, id: RelId, out: &mut String) {
        out.push_str(&format!("[e{}", id));
        if let Some(r) = self.rels.get(&id) {
            out.push(':');
            out.push_str(&r.typ);
            if !r.props.is_empty() {
                out.push(' ');
                render_map(&r.props, self, out);
            }
        }
        out.push(']');
    }

    /// `(n1)-[e1:KNOWS]->(n2)<-[e4:LIKES]-(n3)`: no properties or labels.
    pub fn render_path(&self, p: &Path, out: &mut String) {
        out.push_str(&format!("(n{})", p.nodes[0]));
        for (i, rid) in p.rels.iter().enumerate() {
            let typ = self.rels.get(rid).map(|r| r.typ.as_str()).unwrap_or("");
            let forward = self.rels.get(rid).is_none_or(|r| r.src == p.nodes[i]);
            if forward {
                out.push_str(&format!("-[e{}:{}]->", rid, typ));
            } else {
                out.push_str(&format!("<-[e{}:{}]-", rid, typ));
            }
            out.push_str(&format!("(n{})", p.nodes[i + 1]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rollback_restores_everything() {
        let mut g = Graph::new();
        let a = g.create_node(["P".to_string()].into(), Props::new());
        g.create_index("P", "name");
        g.begin();
        let b = g.create_node(BTreeSet::new(), Props::new());
        g.create_rel("R".into(), a, b, Props::new());
        g.set_prop(Entity::Node(a), "name", Value::Str("Ann".into()));
        g.add_label(b, "Q");
        g.rollback();
        assert_eq!(g.node_count(), 1);
        assert_eq!(g.rel_count(), 0);
        assert!(g.node(a).unwrap().props.is_empty());
        assert_eq!(g.index("P", "name").unwrap().len(), 0);
        assert_eq!(g.create_node(BTreeSet::new(), Props::new()), b);
    }
}
