//! Users and what their roles allow.

use std::fmt;

use super::Depot;
use crate::error::Result;
use crate::fail;

/// The user a script starts as: an admin.
pub const SYSTEM: &str = "system";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Admin,
    Sales,
    Warehouse,
    Accounts,
    Viewer,
}

impl Role {
    pub fn parse(s: &str) -> Result<Role> {
        Ok(match s {
            "admin" => Role::Admin,
            "sales" => Role::Sales,
            "warehouse" => Role::Warehouse,
            "accounts" => Role::Accounts,
            "viewer" => Role::Viewer,
            _ => fail!("invalid role {s}"),
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Sales => "sales",
            Role::Warehouse => "warehouse",
            Role::Accounts => "accounts",
            Role::Viewer => "viewer",
        }
    }

    /// Whether this role may do work in an area.
    pub fn may(self, area: Area) -> bool {
        match area {
            Area::View => true,
            Area::Admin => self == Role::Admin,
            Area::Sales => matches!(self, Role::Admin | Role::Sales),
            Area::Warehouse => matches!(self, Role::Admin | Role::Warehouse),
            Area::Accounts => matches!(self, Role::Admin | Role::Accounts),
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// The kinds of work commands do, for deciding who may do them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// Only showing things.
    View,
    Sales,
    Warehouse,
    Accounts,
    /// Everything else.
    Admin,
}

#[derive(Debug, Clone)]
pub struct User {
    pub name: String,
    pub role: Role,
}

/// User names are lower-case letters and digits.
pub fn valid_user_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

impl Depot {
    pub fn user_role(&self, name: &str) -> Result<Role> {
        if name == SYSTEM {
            return Ok(Role::Admin);
        }
        match self.users.get(name) {
            Some(u) => Ok(u.role),
            None => fail!("no user {name}"),
        }
    }

    pub fn add_user(&mut self, name: &str, role: Role) -> Result<()> {
        if !valid_user_name(name) {
            fail!("invalid user name {name}");
        }
        if name == SYSTEM || self.users.contains_key(name) {
            fail!("user {name} already exists");
        }
        self.made(name.to_string());
        self.users.insert(name.to_string(), User { name: name.to_string(), role });
        Ok(())
    }

    /// Every user, the built-in one included, by name.
    pub fn all_users(&self) -> Vec<User> {
        let mut v: Vec<User> = self.users.values().cloned().collect();
        v.push(User { name: SYSTEM.to_string(), role: Role::Admin });
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
}
