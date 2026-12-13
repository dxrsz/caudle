//! `derive json Name`: the two functions that turn a struct or enum into a
//! `json::Value` and back, written as ordinary Caudle definitions. They are
//! written again whenever the type changes (see `Db::put`).

use crate::check::hook_name;
use crate::syntax::{leaf, scope_of, Item, ItemKind, Param, Ty};

/// The first words of the comment on a derived function: what marks it as
/// one to write again when its type changes.
pub const MARK: &str = "Derived from";

pub struct Derived {
    /// The two definitions, as source text under a `scope` line.
    pub text: String,
    /// The named types the functions call the functions of, as written.
    pub needs: Vec<String>,
}

struct Gen {
    n: usize,
    needs: Vec<String>,
    /// The type derived for, for messages.
    of: String,
    /// While reading a field: its name, which an error is to start with.
    field: Option<String>,
}

fn pad(out: &mut String, ind: usize, line: &str) {
    for _ in 0..ind {
        out.push_str("  ");
    }
    out.push_str(line);
    out.push('\n');
}

impl Gen {
    fn fresh(&mut self) -> usize {
        self.n += 1;
        self.n
    }

    fn refuse<T>(&self, t: &Ty, why: &str) -> Result<T, String> {
        Err(format!("`derive json {}`: a {t} {why}; write `{}` and `{}` by hand for it", self.of, leaf(&hook_name(&self.of, "to_json")), leaf(&hook_name(&self.of, "from_json"))))
    }

    /// Statements (into `out`) and then an expression: `src` as a `json::Value`.
    fn enc(&mut self, t: &Ty, src: &str, out: &mut String, ind: usize) -> Result<String, String> {
        Ok(match t {
            Ty::Int => format!("json::num({src})"),
            Ty::Bool => format!("json::boolean({src})"),
            Ty::Float => format!("json::decimal({src})"),
            Ty::Text => format!("json::string({src})"),
            Ty::Struct(n) => {
                self.needs.push(n.clone());
                format!("{}({src})", hook_name(n, "to_json"))
            }
            Ty::List(item) => {
                let k = self.fresh();
                pad(out, ind, &format!("var j_a{k} = json::arr()"));
                pad(out, ind, &format!("for j_x{k} in {src} {{"));
                let e = self.enc(item, &format!("j_x{k}"), out, ind + 1)?;
                pad(out, ind + 1, &format!("json::push(j_a{k}, {e})"));
                pad(out, ind, "}");
                format!("j_a{k}")
            }
            Ty::Opt(inner) => {
                let k = self.fresh();
                pad(out, ind, &format!("var j_o{k} = json::null()"));
                pad(out, ind, &format!("match {src} {{"));
                pad(out, ind + 1, &format!("some(j_x{k}) {{"));
                let e = self.enc(inner, &format!("j_x{k}"), out, ind + 2)?;
                pad(out, ind + 2, &format!("j_o{k} = {e}"));
                pad(out, ind + 1, "}");
                pad(out, ind + 1, "none { }");
                pad(out, ind, "}");
                format!("j_o{k}")
            }
            Ty::Map(key, value) => {
                if !matches!(**key, Ty::Text | Ty::Int) {
                    return self.refuse(t, "has keys that are neither text nor int, and a JSON object's are text");
                }
                let k = self.fresh();
                pad(out, ind, &format!("var j_m{k} = json::obj()"));
                pad(out, ind, &format!("for (j_k{k}, j_x{k}) in entries({src}) {{"));
                let e = self.enc(value, &format!("j_x{k}"), out, ind + 1)?;
                let key = if **key == Ty::Text { format!("j_k{k}") } else { format!("@str(j_k{k})") };
                pad(out, ind + 1, &format!("json::set(j_m{k}, {key}, {e})"));
                pad(out, ind, "}");
                format!("j_m{k}")
            }
            Ty::Tuple(parts) => {
                let k = self.fresh();
                let names: Vec<String> = (0..parts.len()).map(|i| format!("j_p{k}_{i}")).collect();
                pad(out, ind, &format!("let ({}) = {src}", names.join(", ")));
                let mut items = Vec::new();
                for (p, n) in parts.iter().zip(&names) {
                    items.push(self.enc(p, n, out, ind)?);
                }
                format!("json::array([{}])", items.join(", "))
            }
            Ty::Of(..) => return self.refuse(t, "has type parameters"),
            Ty::Result(..) => return self.refuse(t, "has no one form in JSON"),
            Ty::Big => return self.refuse(t, "has no form in JSON that every reader keeps whole"),
            _ => return self.refuse(t, "cannot be written as JSON"),
        })
    }

    /// `call?`, with the field being read named in front of its error.
    fn tried(&self, call: &str) -> String {
        match &self.field {
            Some(f) => format!("map_err({call}, |j_e| \"{f}: \" + j_e)?"),
            None => format!("{call}?"),
        }
    }

    /// Statements and then an expression: the `json::Value` named `src` as
    /// a `t`. The statements may return an error from the function.
    fn dec(&mut self, t: &Ty, src: &str, out: &mut String, ind: usize) -> Result<String, String> {
        Ok(match t {
            Ty::Int => self.tried(&format!("json::as_int({src})")),
            Ty::Bool => self.tried(&format!("json::as_bool({src})")),
            Ty::Float => self.tried(&format!("json::as_float({src})")),
            Ty::Text => self.tried(&format!("json::as_text({src})")),
            Ty::Struct(n) => {
                self.needs.push(n.clone());
                self.tried(&format!("{}({src})", hook_name(n, "from_json")))
            }
            Ty::List(item) => {
                let k = self.fresh();
                pad(out, ind, &format!("var j_l{k}: {t} = []"));
                pad(out, ind, &format!("for j_x{k} in json::as_list({src})? {{"));
                let e = self.dec(item, &format!("j_x{k}"), out, ind + 1)?;
                pad(out, ind + 1, &format!("@push(j_l{k}, {e})"));
                pad(out, ind, "}");
                format!("j_l{k}")
            }
            Ty::Opt(inner) => {
                let k = self.fresh();
                pad(out, ind, &format!("var j_o{k}: {t} = none"));
                pad(out, ind, &format!("if json::kind({src}) != \"null\" {{"));
                let e = self.dec(inner, src, out, ind + 1)?;
                pad(out, ind + 1, &format!("j_o{k} = some({e})"));
                pad(out, ind, "}");
                format!("j_o{k}")
            }
            Ty::Map(key, value) => {
                if !matches!(**key, Ty::Text | Ty::Int) {
                    return self.refuse(t, "has keys that are neither text nor int, and a JSON object's are text");
                }
                let k = self.fresh();
                pad(out, ind, &format!("var j_m{k}: {t} = {{}}"));
                pad(out, ind, &format!("if json::kind({src}) != \"object\" {{"));
                pad(out, ind + 1, &format!("return err(\"expected an object but found \" + json::describe({src}))"));
                pad(out, ind, "}");
                pad(out, ind, &format!("for j_k{k} in json::keys({src}) {{"));
                pad(out, ind + 1, &format!("let j_x{k} = json::get({src}, j_k{k})?"));
                let e = self.dec(value, &format!("j_x{k}"), out, ind + 1)?;
                // (A key that should be a number is read as JSON reads one.)
                let key = if **key == Ty::Text { format!("j_k{k}") } else { format!("json::as_int(json::parse(j_k{k})?)?") };
                pad(out, ind + 1, &format!("j_m{k}[{key}] = {e}"));
                pad(out, ind, "}");
                format!("j_m{k}")
            }
            Ty::Tuple(parts) => {
                let k = self.fresh();
                pad(out, ind, &format!("let j_t{k} = json::as_list({src})?"));
                pad(out, ind, &format!("if @len(j_t{k}) != {} {{", parts.len()));
                pad(out, ind + 1, &format!("return err(\"expected an array of {} but found \" + json::describe({src}))", parts.len()));
                pad(out, ind, "}");
                let mut items = Vec::new();
                for (i, p) in parts.iter().enumerate() {
                    items.push(self.dec(p, &format!("j_t{k}[{i}]"), out, ind)?);
                }
                format!("({})", items.join(", "))
            }
            Ty::Of(..) => return self.refuse(t, "has type parameters"),
            Ty::Result(..) => return self.refuse(t, "has no one form in JSON"),
            Ty::Big => return self.refuse(t, "has no form in JSON that every reader keeps whole"),
            _ => return self.refuse(t, "cannot be read from JSON"),
        })
    }

    /// Reads the fields `fields` out of the object named `obj`; gives the
    /// expression for each. A field that is an option may be absent.
    fn fields(&mut self, fields: &[Param], obj: &str, out: &mut String, ind: usize) -> Result<Vec<String>, String> {
        let mut exprs = Vec::new();
        for f in fields {
            let k = self.fresh();
            let quoted = format!("\"{}\"", f.name);
            if matches!(f.ty, Ty::Opt(_)) {
                pad(out, ind, &format!("var j_f{k} = json::null()"));
                pad(out, ind, &format!("if json::has({obj}, {quoted}) {{"));
                pad(out, ind + 1, &format!("j_f{k} = json::get({obj}, {quoted})?"));
                pad(out, ind, "}");
            } else {
                pad(out, ind, &format!("let j_f{k} = json::get({obj}, {quoted})?"));
            }
            self.field = Some(f.name.clone());
            let e = self.dec(&f.ty, &format!("j_f{k}"), out, ind);
            self.field = None;
            exprs.push(e?);
        }
        Ok(exprs)
    }
}

/// The two functions for the struct or enum `item`.
pub fn json(item: &Item) -> Result<Derived, String> {
    let name = leaf(&item.name).to_string();
    let (to, from) = (leaf(&hook_name(&item.name, "to_json")).to_string(), leaf(&hook_name(&item.name, "from_json")).to_string());
    let mut g = Gen { n: 0, needs: Vec::new(), of: name.clone(), field: None };
    let mut s = format!("scope {}\n\n", scope_of(&item.name));
    let mark = |what: &str| format!("// {MARK} `{name}` by `derive json {name}`, and written again whenever `{name}` changes: {what}\n");
    match &item.kind {
        ItemKind::Struct(fields) => {
            s.push_str(&mark(&format!("a `{name}` as a JSON object of its fields.")));
            s.push_str(&format!("fn {to}(j_v: {name}) -> json::Value {{\n"));
            let mut pairs = Vec::new();
            for f in fields {
                let e = g.enc(&f.ty, &format!("j_v.{}", f.name), &mut s, 1)?;
                pairs.push(format!("(\"{}\", {e})", f.name));
            }
            if pairs.is_empty() {
                pad(&mut s, 1, "return json::obj()");
            } else {
                pad(&mut s, 1, &format!("return json::object([{}])", pairs.join(", ")));
            }
            s.push_str("}\n\n");
            s.push_str(&mark(&format!("the `{name}` a JSON object holds, or what is wrong with it. A field that is an option may be absent or null.")));
            s.push_str(&format!("fn {from}(j_v: json::Value) -> result[{name}] {{\n"));
            pad(&mut s, 1, "if json::kind(j_v) != \"object\" {");
            pad(&mut s, 2, &format!("return err(\"expected a {name} (an object) but found \" + json::describe(j_v))"));
            pad(&mut s, 1, "}");
            let exprs = g.fields(fields, "j_v", &mut s, 1)?;
            let parts: Vec<String> = fields.iter().zip(&exprs).map(|(f, e)| format!("{}: {e}", f.name)).collect();
            pad(&mut s, 1, &format!("return ok({name} {{ {} }})", parts.join(", ")));
            s.push_str("}\n");
        }
        ItemKind::Enum(variants) => {
            s.push_str(&mark("a variant with no fields as its name, any other as an object of one field, named for the variant, that holds its fields."));
            s.push_str(&format!("fn {to}(j_v: {name}) -> json::Value {{\n"));
            pad(&mut s, 1, "match j_v {");
            for (v, fields) in variants {
                if fields.is_empty() {
                    pad(&mut s, 2, &format!("{v} {{ return json::string(\"{v}\") }}"));
                    continue;
                }
                let binds: Vec<String> = (0..fields.len()).map(|i| format!("j_b{i}")).collect();
                pad(&mut s, 2, &format!("{v}({}) {{", binds.join(", ")));
                let mut pairs = Vec::new();
                for (f, b) in fields.iter().zip(&binds) {
                    let e = g.enc(&f.ty, b, &mut s, 3)?;
                    pairs.push(format!("(\"{}\", {e})", f.name));
                }
                pad(&mut s, 3, &format!("return json::object([(\"{v}\", json::object([{}]))])", pairs.join(", ")));
                pad(&mut s, 2, "}");
            }
            pad(&mut s, 1, "}");
            s.push_str("}\n\n");
            s.push_str(&mark(&format!("the `{name}` a JSON value holds, or what is wrong with it.")));
            s.push_str(&format!("fn {from}(j_v: json::Value) -> result[{name}] {{\n"));
            pad(&mut s, 1, "if json::kind(j_v) == \"text\" {");
            pad(&mut s, 2, "let j_n = json::as_text(j_v)?");
            for (v, fields) in variants {
                if fields.is_empty() {
                    pad(&mut s, 2, &format!("if j_n == \"{v}\" {{"));
                    pad(&mut s, 3, &format!("return ok({name}.{v})"));
                    pad(&mut s, 2, "}");
                }
            }
            pad(&mut s, 2, &format!("return err(\"{name} has no variant without fields named \" + j_n)"));
            pad(&mut s, 1, "}");
            pad(&mut s, 1, "let j_ks = json::keys(j_v)");
            pad(&mut s, 1, "if @len(j_ks) != 1 {");
            pad(&mut s, 2, &format!("return err(\"expected a {name} (a variant's name, or an object of one field named for the variant) but found \" + json::describe(j_v))"));
            pad(&mut s, 1, "}");
            pad(&mut s, 1, "let j_in = json::get(j_v, j_ks[0])?");
            for (v, fields) in variants {
                if fields.is_empty() {
                    continue;
                }
                pad(&mut s, 1, &format!("if j_ks[0] == \"{v}\" {{"));
                let exprs = g.fields(fields, "j_in", &mut s, 2)?;
                pad(&mut s, 2, &format!("return ok({name}.{v}({}))", exprs.join(", ")));
                pad(&mut s, 1, "}");
            }
            pad(&mut s, 1, &format!("return err(\"{name} has no variant with fields named \" + j_ks[0])"));
            s.push_str("}\n");
        }
        _ => return Err(format!("`derive json {name}`: `{name}` is not a struct or an enum")),
    }
    g.needs.sort();
    g.needs.dedup();
    Ok(Derived { text: s, needs: g.needs })
}
