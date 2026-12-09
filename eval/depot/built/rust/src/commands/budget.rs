use super::{Args, Command, Output, args};
use crate::date::Month;
use crate::domain::Depot;
use crate::domain::budget::BudgetLine;
use crate::domain::ledger::AccountKind;
use crate::error::Result;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("budget set", "budget set ACCOUNT YYYY-MM AMOUNT", set));
    cmds.push(Command::change("budget copy", "budget copy YYYY-MM YYYY-MM", copy));
    cmds.push(Command::query("report budget", "report budget YYYY-MM [YYYY-MM]", report));
}

fn set(d: &mut Depot, a: &Args) -> Result<Output> {
    let account = d.account(&a[0])?;
    let m = Month::parse(&a[1])?;
    let amount = args::non_negative_money(&a[2])?;
    d.set_budget(account, m, amount)?;
    Ok(vec![format!("budget {account} {m} {amount}")])
}

fn copy(d: &mut Depot, a: &Args) -> Result<Output> {
    let (from, to) = (Month::parse(&a[0])?, Month::parse(&a[1])?);
    let n = d.copy_budgets(from, to);
    Ok(vec![format!("copied {n} budget{} from {from} to {to}", if n == 1 { "" } else { "s" })])
}

/// Actual as a whole percentage of budget, halves up; `-` with no budget.
fn pct(actual: Money, budget: Option<Money>) -> String {
    match budget {
        Some(b) if b != Money::ZERO => format!("{}%", Money(actual.cents() * 100).scale(1, b.cents()).cents()),
        _ => "-".to_string(),
    }
}

fn report(d: &mut Depot, a: &Args) -> Result<Output> {
    let from = Month::parse(&a[0])?;
    let to = a.get(1).map(|m| Month::parse(m)).transpose()?.unwrap_or(from);
    let lines = d.budget_report(from, to);
    let mut t = Table::new(&[
        ("account", Left),
        ("name", Left),
        ("budget", Right),
        ("actual", Right),
        ("variance", Right),
        ("pct", Right),
    ]);
    let money = |m: Option<Money>| m.map_or("-".to_string(), |m| m.to_string());
    for (kind, label) in [(AccountKind::Income, "income"), (AccountKind::Expense, "expenses")] {
        let group: Vec<&BudgetLine> = lines.iter().filter(|l| l.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        for l in &group {
            let name = d.ledger.accounts.get(&l.account).cloned().unwrap_or_default();
            t.row(vec![
                l.account.to_string(),
                name,
                money(l.budget),
                l.actual.to_string(),
                l.variance().to_string(),
                pct(l.actual, l.budget),
            ]);
        }
        let total = BudgetLine {
            account: 0,
            kind,
            budget: Some(group.iter().filter_map(|l| l.budget).sum()),
            actual: group.iter().map(|l| l.actual).sum(),
        };
        t.row(vec![
            "TOTAL".into(),
            label.into(),
            money(total.budget),
            total.actual.to_string(),
            total.variance().to_string(),
            pct(total.actual, total.budget),
        ]);
    }
    Ok(t.render())
}
