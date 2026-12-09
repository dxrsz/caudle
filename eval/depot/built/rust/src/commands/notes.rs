use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("note add", "note add KIND ID TEXT", note_add));
    cmds.push(Command::query("note list", "note list KIND ID", note_list));
    cmds.push(Command::change("note remove", "note remove KIND ID NO", note_remove));
    cmds.push(Command::change("tag add", "tag add KIND ID TAG", tag_add));
    cmds.push(Command::change("tag remove", "tag remove KIND ID TAG", tag_remove));
    cmds.push(Command::query("tag list", "tag list", tag_list));
    cmds.push(Command::query("tag show", "tag show TAG", tag_show));
}

fn note_add(d: &mut Depot, a: &Args) -> Result<Output> {
    let key = d.record_key(&a[0], &a[1])?;
    let no = d.add_note(key, &a[2])?;
    Ok(vec![format!("added note {no} to {} {}", a[0], a[1])])
}

fn note_list(d: &mut Depot, a: &Args) -> Result<Output> {
    let key = d.record_key(&a[0], &a[1])?;
    let mut t = Table::new(&[("no", Right), ("date", Left), ("user", Left), ("note", Left)]);
    for n in d.notes_of(&key) {
        t.row(vec![n.no.to_string(), n.date.to_string(), n.user.clone(), n.text.clone()]);
    }
    Ok(t.render())
}

fn note_remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let key = d.record_key(&a[0], &a[1])?;
    let no = match a[2].parse::<u32>() {
        Ok(n) if a[2].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid number {}", a[2]),
    };
    d.remove_note(&key, no)?;
    Ok(vec![format!("removed note {no} from {} {}", a[0], a[1])])
}

fn tag_add(d: &mut Depot, a: &Args) -> Result<Output> {
    let key = d.record_key(&a[0], &a[1])?;
    d.add_tag(key, &a[2])?;
    Ok(vec![format!("tagged {} {} {}", a[0], a[1], a[2])])
}

fn tag_remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let key = d.record_key(&a[0], &a[1])?;
    d.remove_tag(&key, &a[2])?;
    Ok(vec![format!("untagged {} {} {}", a[0], a[1], a[2])])
}

fn tag_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("tag", Left), ("count", Right)]);
    for (tag, n) in d.tag_counts() {
        t.row(vec![tag, n.to_string()]);
    }
    Ok(t.render())
}

fn tag_show(d: &mut Depot, a: &Args) -> Result<Output> {
    let mut t = Table::new(&[("kind", Left), ("id", Left), ("name", Left)]);
    for key in d.tagged(&a[0]) {
        let name = d.record_name(&key);
        t.row(vec![key.0, key.1, name]);
    }
    Ok(t.render())
}
