//! The clauses that change the graph: CREATE, SET and REMOVE.

use std::collections::BTreeSet;

use crate::ast::*;
use crate::error::{At, Result};
use crate::eval::Row;
use crate::exec::Executor;
use crate::graph::{Entity, NodeId, Props, RelId};
use crate::matcher::Matcher;
use crate::triggers::Event;
use crate::value::{Path, Value};
use crate::{err, err_at};

/// One change to make, worked out before any is made so that every
/// assignment sees the values as they were.
enum Change {
    SetProp(Entity, String, Value),
    Replace(Entity, Props),
    Merge(Entity, Props),
    AddLabel(NodeId, String),
    RemoveProp(Entity, String),
    RemoveLabel(NodeId, String),
}

impl<'g> Executor<'g> {
    pub(crate) fn create(&mut self, patterns: &[Pattern], rows: Vec<Row>) -> Result<Vec<Row>> {
        let mut out = Vec::with_capacity(rows.len());
        for mut row in rows {
            for pat in patterns {
                self.create_pattern(pat, &mut row, false)?;
            }
            out.push(row);
        }
        Ok(out)
    }

    /// Creates a pattern's missing parts. For MERGE, an undirected
    /// relationship is created left to right and null properties are errors.
    fn create_pattern(&mut self, pat: &Pattern, row: &mut Row, merge: bool) -> Result<()> {
        let mut nodes = vec![self.create_node(&pat.start, row, merge)?];
        let mut rels = Vec::new();
        for (rp, np) in &pat.steps {
            let next = self.create_node(np, row, merge)?;
            let prev = *nodes.last().unwrap();
            let (src, dst) = match rp.dir {
                Direction::Out => (prev, next),
                Direction::In => (next, prev),
                Direction::Both if merge => (prev, next),
                Direction::Both => return err_at!(rp.pos, "only directed relationships can be created"),
            };
            if rp.types.len() != 1 {
                return err_at!(rp.pos, "a created relationship needs exactly one type");
            }
            if rp.length.is_some() {
                return err_at!(rp.pos, "cannot create a variable-length relationship");
            }
            if let Some(v) = &rp.var
                && row.contains_key(v)
            {
                return err_at!(rp.pos, "variable {} is already defined", v);
            }
            let props = self.eval_props(rp.props.as_ref(), row, merge)?;
            self.stats.props_set += props.len();
            self.note_origin(rp.pos);
            let what = format!("create relationship :{}", rp.types[0]);
            self.may_write_node(src, &what)?;
            self.may_write_node(dst, &what)?;
            let rid = self.graph.create_rel(rp.types[0].clone(), src, dst, props);
            self.stats.rels_created += 1;
            if let Some(v) = &rp.var {
                row.insert(v.clone(), Value::Rel(rid));
            }
            rels.push(rid);
            nodes.push(next);
        }
        if let Some(pv) = &pat.var {
            row.insert(pv.clone(), Value::Path(Path { nodes, rels }));
        }
        Ok(())
    }

    /// Creates the node a pattern describes, or reuses the bound one.
    fn create_node(&mut self, np: &NodePat, row: &mut Row, merge: bool) -> Result<NodeId> {
        if let Some(v) = &np.var
            && let Some(bound) = row.get(v)
        {
            if !np.labels.is_empty() || np.props.is_some() {
                return err_at!(np.pos, "variable {} is already defined", v);
            }
            return match bound {
                Value::Node(id) => Ok(*id),
                other => err_at!(np.pos, "variable {} is a {}, not a node", v, other.type_name()),
            };
        }
        let props = self.eval_props(np.props.as_ref(), row, merge)?;
        let labels: BTreeSet<String> = np.labels.iter().cloned().collect();
        self.stats.props_set += props.len();
        self.stats.labels_added += labels.len();
        self.stats.nodes_created += 1;
        let text: String = labels.iter().map(|l| format!(":{}", l)).collect();
        let what = if text.is_empty() { "create node".to_string() } else { format!("create node {}", text) };
        self.may_write(&labels, &what)?;
        self.note_origin(np.pos);
        let id = self.graph.create_node(labels, props);
        self.events.push(Event::Created(id));
        if let Some(v) = &np.var {
            row.insert(v.clone(), Value::Node(id));
        }
        Ok(id)
    }

    /// Evaluates a property map, dropping null values (which MERGE refuses).
    fn eval_props(&self, e: Option<&Expr>, row: &Row, merge: bool) -> Result<Props> {
        let Some(e) = e else { return Ok(Props::new()) };
        match self.ctx().eval(e, row)? {
            Value::Map(m) => {
                let mut props = Props::new();
                for (k, v) in m {
                    if v.is_null() {
                        if merge {
                            return err!("cannot merge using a null value for property {}", k);
                        }
                        continue;
                    }
                    check_storable(&v)?;
                    props.insert(k, v);
                }
                Ok(props)
            }
            other => err!("expected a map of properties but got {}", other.type_name()),
        }
    }

    pub(crate) fn merge(&mut self, m: &Merge, rows: Vec<Row>) -> Result<Vec<Row>> {
        let pattern = std::slice::from_ref(&m.pattern);
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let found = {
                let ctx = self.ctx();
                Matcher::new(&ctx).match_all(pattern, &row)?
            };
            if found.is_empty() {
                let mut r = row;
                self.create_pattern(&m.pattern, &mut r, true)?;
                self.set(&m.on_create, std::slice::from_ref(&r))?;
                out.push(r);
            } else {
                self.set(&m.on_match, &found)?;
                out.extend(found);
            }
        }
        Ok(out)
    }

    pub(crate) fn set(&mut self, items: &[SetItem], rows: &[Row]) -> Result<()> {
        let mut changes = Vec::new();
        for row in rows {
            for item in items {
                let pos = item.pos();
                self.set_item(item, row, &mut changes).at(pos)?;
            }
        }
        self.apply(changes)
    }

    /// Works out the changes one SET item makes for one row.
    fn set_item(&self, item: &SetItem, row: &Row, changes: &mut Vec<(usize, Change)>) -> Result<()> {
        let ctx = self.ctx();
        let pos = item.pos();
        match item {
            SetItem::Prop { target, key, value, .. } => {
                let t = ctx.eval(target, row)?;
                let v = ctx.eval(value, row)?;
                if let Some(e) = entity(&t, "SET")? {
                    check_storable(&v)?;
                    changes.push((pos, Change::SetProp(e, key.clone(), v)));
                }
            }
            SetItem::Labels { var, labels, .. } => {
                if let Some(id) = node_var(row, var)? {
                    for l in labels {
                        changes.push((pos, Change::AddLabel(id, l.clone())));
                    }
                }
            }
            SetItem::Replace { var, value, .. } | SetItem::Merge { var, value, .. } => {
                let t = lookup(row, var)?;
                let Some(e) = entity(&t, "SET")? else { return Ok(()) };
                let map = match ctx.eval(value, row)? {
                    Value::Map(m) => m,
                    Value::Node(id) => ctx.graph.node(id).map(|n| n.props.clone()).unwrap_or_default(),
                    Value::Rel(id) => ctx.graph.rel(id).map(|r| r.props.clone()).unwrap_or_default(),
                    Value::Null if matches!(item, SetItem::Replace { .. }) => Props::new(),
                    other => return err!("SET expected a Map, not {}", other.type_name()),
                };
                for v in map.values() {
                    check_storable(v)?;
                }
                changes.push((
                    pos,
                    match item {
                        SetItem::Replace { .. } => Change::Replace(e, map),
                        _ => Change::Merge(e, map),
                    },
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn remove(&mut self, items: &[RemoveItem], rows: &[Row]) -> Result<()> {
        let ctx = self.ctx();
        let mut changes = Vec::new();
        for row in rows {
            for item in items {
                let pos = item.pos();
                match item {
                    RemoveItem::Prop { target, key, .. } => {
                        if let Some(e) = entity(&ctx.eval(target, row).at(pos)?, "REMOVE").at(pos)? {
                            changes.push((pos, Change::RemoveProp(e, key.clone())));
                        }
                    }
                    RemoveItem::Labels { var, labels, .. } => {
                        if let Some(id) = node_var(row, var).at(pos)? {
                            for l in labels {
                                changes.push((pos, Change::RemoveLabel(id, l.clone())));
                            }
                        }
                    }
                }
            }
        }
        self.apply(changes)
    }

    pub(crate) fn delete(&mut self, detach: bool, exprs: &[(Expr, usize)], rows: &[Row]) -> Result<()> {
        let ctx = self.ctx();
        // Each node or relationship with where the expression naming it is.
        let mut nodes: Vec<(NodeId, usize)> = Vec::new();
        let mut rels: Vec<(RelId, usize)> = Vec::new();
        for row in rows {
            for (e, pos) in exprs {
                let mut ns = Vec::new();
                let mut rs = Vec::new();
                collect_deletions(ctx.eval(e, row).at(*pos)?, &mut ns, &mut rs).at(*pos)?;
                nodes.extend(ns.into_iter().map(|n| (n, *pos)));
                rels.extend(rs.into_iter().map(|r| (r, *pos)));
            }
        }
        for (rid, pos) in rels {
            self.note_origin(pos);
            self.may_write_rel(rid, "delete relationship")?;
            if self.graph.delete_rel(rid) {
                self.stats.rels_deleted += 1;
            }
        }
        for (nid, pos) in nodes {
            self.note_origin(pos);
            if self.graph.node(nid).is_none() {
                continue;
            }
            self.may_write_node(nid, "delete node")?;
            let Some(n) = self.graph.node(nid) else { continue };
            let attached: Vec<RelId> = n.out.iter().chain(n.inc.iter()).copied().collect();
            if !attached.is_empty() {
                if !detach {
                    return err_at!(pos, "cannot delete n{} because it still has relationships", nid);
                }
                for rid in attached {
                    self.may_write_rel(rid, "delete relationship")?;
                    if self.graph.delete_rel(rid) {
                        self.stats.rels_deleted += 1;
                    }
                }
            }
            let labels = n_labels(self, nid);
            if self.graph.delete_node(nid) {
                self.stats.nodes_deleted += 1;
                self.events.push(Event::Deleted(nid, labels));
            }
        }
        Ok(())
    }

    fn apply(&mut self, changes: Vec<(usize, Change)>) -> Result<()> {
        for (pos, c) in changes {
            self.note_origin(pos);
            match c {
                Change::SetProp(e, key, v) => self.set_prop(e, key, v, true)?,
                Change::Replace(e, map) => {
                    let old: Vec<String> = self.graph.props(e).map(|p| p.keys().cloned().collect()).unwrap_or_default();
                    for k in old {
                        if !map.get(&k).is_some_and(|v| !v.is_null()) {
                            self.set_prop(e, k, Value::Null, true)?;
                        }
                    }
                    for (k, v) in map {
                        self.set_prop(e, k, v, true)?;
                    }
                }
                Change::Merge(e, map) => {
                    for (k, v) in map {
                        self.set_prop(e, k, v, true)?;
                    }
                }
                Change::AddLabel(id, l) => {
                    let mut labels = n_labels(self, id);
                    labels.insert(l.clone());
                    self.may_write(&labels, &format!("add label :{}", l))?;
                    if self.graph.add_label(id, &l) {
                        self.stats.labels_added += 1;
                    }
                }
                Change::RemoveProp(e, k) => self.set_prop(e, k, Value::Null, false)?,
                Change::RemoveLabel(id, l) => {
                    self.may_write_node(id, &format!("remove label :{}", l))?;
                    if self.graph.remove_label(id, &l) {
                        self.stats.labels_removed += 1;
                    }
                }
            }
        }
        Ok(())
    }

    /// Sets one property (null removes it), counting what happened. With
    /// `fire`, an ON SET trigger may respond.
    fn set_prop(&mut self, e: Entity, key: String, v: Value, fire: bool) -> Result<()> {
        if self.graph.props(e).is_none() {
            return Ok(());
        }
        match e {
            Entity::Node(id) => self.may_write_node(id, "set property on")?,
            Entity::Rel(id) => self.may_write_rel(id, "set property on")?,
        }
        let removing = v.is_null();
        let new = if fire { Some(v.clone()) } else { None };
        let old = self.graph.set_prop(e, &key, v);
        if let (Some(new), Entity::Node(id)) = (new, e) {
            self.events.push(Event::Set(id, key, old.clone().unwrap_or(Value::Null), new));
        }
        if !removing {
            self.stats.props_set += 1;
        } else if old.is_some() {
            self.stats.props_removed += 1;
        }
        Ok(())
    }

    // ---- permissions ---------------------------------------------------

    /// Fails unless the user may write to nodes with these labels.
    fn may_write(&self, labels: &BTreeSet<String>, what: &str) -> Result<()> {
        match &self.perms {
            Some(p) if !p.can_write(labels) => err!("permission denied: {}", what),
            _ => Ok(()),
        }
    }

    /// `what` is completed with the node's labels.
    fn may_write_node(&self, id: NodeId, what: &str) -> Result<()> {
        if self.perms.is_none() {
            return Ok(());
        }
        let labels = n_labels(self, id);
        let text: String = labels.iter().map(|l| format!(":{}", l)).collect();
        let what = if what.contains(':') || text.is_empty() { what.to_string() } else { format!("{} {}", what, text) };
        self.may_write(&labels, &what)
    }

    /// Writing to a relationship needs write on both its nodes.
    fn may_write_rel(&self, id: RelId, what: &str) -> Result<()> {
        if self.perms.is_none() {
            return Ok(());
        }
        let Some(r) = self.graph.rel(id) else { return Ok(()) };
        let what = format!("{} :{}", what, r.typ);
        let (src, dst) = (r.src, r.dst);
        self.may_write(&n_labels(self, src), &what)?;
        self.may_write(&n_labels(self, dst), &what)
    }
}

fn n_labels(ex: &Executor, id: NodeId) -> std::collections::BTreeSet<String> {
    ex.graph.node(id).map(|n| n.labels.clone()).unwrap_or_default()
}

fn collect_deletions(v: Value, nodes: &mut Vec<NodeId>, rels: &mut Vec<RelId>) -> Result<()> {
    match v {
        Value::Null => {}
        Value::Node(id) => nodes.push(id),
        Value::Rel(id) => rels.push(id),
        Value::List(items) => {
            for i in items {
                collect_deletions(i, nodes, rels)?;
            }
        }
        Value::Path(p) => {
            rels.extend(p.rels);
            nodes.extend(p.nodes);
        }
        Value::Remote(r) => return err!("cannot change graph {} while using another", r.name),
        other => return err!("DELETE expected a Node or Relationship, not {}", other.type_name()),
    }
    Ok(())
}

fn lookup(row: &Row, var: &str) -> Result<Value> {
    match row.get(var) {
        Some(v) => Ok(v.clone()),
        None => err!("variable {} is not defined", var),
    }
}

/// The node a variable holds, or `None` if it is null.
fn node_var(row: &Row, var: &str) -> Result<Option<NodeId>> {
    match lookup(row, var)? {
        Value::Node(id) => Ok(Some(id)),
        Value::Null => Ok(None),
        Value::Remote(r) => err!("cannot change graph {} while using another", r.name),
        other => err!("only nodes have labels, not {}", other.type_name()),
    }
}

/// The node or relationship a value is, or `None` if it is null.
fn entity(v: &Value, clause: &str) -> Result<Option<Entity>> {
    match v {
        Value::Node(id) => Ok(Some(Entity::Node(*id))),
        Value::Rel(id) => Ok(Some(Entity::Rel(*id))),
        Value::Null => Ok(None),
        Value::Remote(r) => err!("cannot change graph {} while using another", r.name),
        other => err!("{} expected a Node or Relationship, not {}", clause, other.type_name()),
    }
}

/// Property values may be numbers, text, booleans, or lists of those.
pub fn check_storable(v: &Value) -> Result<()> {
    match v {
        Value::Map(_) | Value::Node(_) | Value::Rel(_) | Value::Path(_) | Value::Remote(_) => {
            err!("cannot store a {} as a property value", v.type_name())
        }
        Value::List(items) => {
            for i in items {
                if matches!(
                    i,
                    Value::List(_) | Value::Map(_) | Value::Node(_) | Value::Rel(_) | Value::Path(_) | Value::Remote(_)
                ) {
                    return err!("cannot store a List containing {} as a property value", i.type_name());
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
