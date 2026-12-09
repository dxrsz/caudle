//! Users, roles and what each role may read and write.

use std::collections::{BTreeMap, BTreeSet};

use crate::err;
use crate::error::Result;
use crate::output::Table;
use crate::value::Value;

/// The user every script starts as.
pub const ROOT: &str = "root";
pub const ADMIN: &str = "admin";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    All,
}

impl Access {
    fn name(self) -> &'static str {
        match self {
            Access::Read => "READ",
            Access::Write => "WRITE",
            Access::All => "ALL",
        }
    }
}

/// What a grant applies to: every label, or one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Everything,
    Label(String),
}

impl Target {
    fn name(&self) -> String {
        match self {
            Target::Everything => "*".to_string(),
            Target::Label(l) => format!(":{}", l),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub access: Access,
    pub target: Target,
    /// A denial carves an exception out of a grant on everything.
    pub deny: bool,
}

#[derive(Debug, Clone)]
pub struct Security {
    /// User name to role.
    users: BTreeMap<String, String>,
    /// Role name to its grants, in the order given.
    roles: BTreeMap<String, Vec<Grant>>,
    current: String,
}

impl Default for Security {
    fn default() -> Self {
        let all = |a| Grant { access: a, target: Target::Everything, deny: false };
        Security {
            users: BTreeMap::from([(ROOT.to_string(), ADMIN.to_string())]),
            roles: BTreeMap::from([
                (ADMIN.to_string(), vec![all(Access::All)]),
                ("writer".to_string(), vec![all(Access::Read), all(Access::Write)]),
                ("reader".to_string(), vec![all(Access::Read)]),
            ]),
            current: ROOT.to_string(),
        }
    }
}

impl Security {
    fn role(&self) -> &str {
        &self.users[&self.current]
    }

    pub fn is_admin(&self) -> bool {
        self.role() == ADMIN
    }

    /// What the current user may do, or `None` if they may do anything.
    pub fn permissions(&self) -> Option<Permissions> {
        if self.is_admin() {
            return None;
        }
        Some(Permissions { grants: self.roles.get(self.role()).cloned().unwrap_or_default() })
    }

    pub fn login(&mut self, user: &str) -> Result<()> {
        if !self.users.contains_key(user) {
            return err!("unknown user {}", user);
        }
        self.current = user.to_string();
        Ok(())
    }

    pub fn create_user(&mut self, user: &str, role: &str) -> Result<()> {
        if self.users.contains_key(user) {
            return err!("user {} already exists", user);
        }
        self.known_role(role)?;
        self.users.insert(user.to_string(), role.to_string());
        Ok(())
    }

    pub fn create_role(&mut self, role: &str) -> Result<()> {
        if self.roles.contains_key(role) {
            return err!("role {} already exists", role);
        }
        self.roles.insert(role.to_string(), Vec::new());
        Ok(())
    }

    fn known_role(&self, role: &str) -> Result<()> {
        if self.roles.contains_key(role) { Ok(()) } else { err!("unknown role {}", role) }
    }

    pub fn grant(&mut self, role: &str, access: Access, target: Target) -> Result<()> {
        self.known_role(role)?;
        let grants = self.roles.get_mut(role).unwrap();
        let denial = Grant { access, target: target.clone(), deny: true };
        if let Some(i) = grants.iter().position(|g| *g == denial) {
            grants.remove(i);
        } else {
            let g = Grant { access, target, deny: false };
            if !grants.contains(&g) {
                grants.push(g);
            }
        }
        Ok(())
    }

    pub fn revoke(&mut self, role: &str, access: Access, target: Target) -> Result<()> {
        self.known_role(role)?;
        let grants = self.roles.get_mut(role).unwrap();
        let g = Grant { access, target: target.clone(), deny: false };
        if let Some(i) = grants.iter().position(|x| *x == g) {
            grants.remove(i);
        } else if let Target::Label(_) = target {
            let broad = grants
                .iter()
                .any(|x| !x.deny && x.target == Target::Everything && (x.access == access || x.access == Access::All));
            let denial = Grant { access, target, deny: true };
            if broad && !grants.contains(&denial) {
                grants.push(denial);
            }
        }
        Ok(())
    }

    pub fn users_table(&self) -> Table {
        Table {
            columns: vec!["USER".into(), "ROLE".into()],
            rows: self.users.iter().map(|(u, r)| vec![Value::Str(u.clone()), Value::Str(r.clone())]).collect(),
        }
    }

    pub fn roles_table(&self) -> Table {
        Table {
            columns: vec!["ROLE".into(), "USERS".into()],
            rows: self
                .roles
                .keys()
                .map(|r| {
                    vec![Value::Str(r.clone()), Value::Int(self.users.values().filter(|x| *x == r).count() as i64)]
                })
                .collect(),
        }
    }

    pub fn grants_table(&self) -> Table {
        let mut rows = Vec::new();
        for (role, grants) in &self.roles {
            for g in grants {
                let access = if g.deny { format!("DENY {}", g.access.name()) } else { g.access.name().to_string() };
                rows.push(vec![Value::Str(role.clone()), Value::Str(access), Value::Str(g.target.name())]);
            }
        }
        Table { columns: vec!["ROLE".into(), "ACCESS".into(), "ON".into()], rows }
    }
}

/// What a user who is not an admin may read and write.
#[derive(Debug, Clone)]
pub struct Permissions {
    grants: Vec<Grant>,
}

impl Permissions {
    fn allows(&self, access: Access, label: Option<&str>) -> bool {
        let covers = |g: &Grant| g.access == access || g.access == Access::All;
        let denied = label.is_some_and(|l| {
            self.grants.iter().any(|g| g.deny && covers(g) && g.target == Target::Label(l.to_string()))
        });
        if denied {
            return false;
        }
        self.grants.iter().any(|g| {
            !g.deny
                && covers(g)
                && match (&g.target, label) {
                    (Target::Everything, _) => true,
                    (Target::Label(t), Some(l)) => t == l,
                    (Target::Label(_), None) => false,
                }
        })
    }

    /// Read on every label (a node without labels needs read on everything).
    pub fn can_read(&self, labels: &BTreeSet<String>) -> bool {
        if labels.is_empty() {
            return self.allows(Access::Read, None);
        }
        labels.iter().all(|l| self.allows(Access::Read, Some(l)))
    }

    pub fn can_write(&self, labels: &BTreeSet<String>) -> bool {
        if labels.is_empty() {
            return self.allows(Access::Write, None);
        }
        labels.iter().all(|l| self.allows(Access::Write, Some(l)))
    }
}
