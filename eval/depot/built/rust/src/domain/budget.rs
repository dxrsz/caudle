//! Budgets for income and expense accounts, month by month.

use super::Depot;
use super::ledger::{AccountCode, AccountKind, account_kind};
use crate::date::Month;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// One account's budget against what happened, over some months.
#[derive(Debug, Clone)]
pub struct BudgetLine {
    pub account: AccountCode,
    pub kind: AccountKind,
    pub budget: Option<Money>,
    pub actual: Money,
}

impl BudgetLine {
    /// Positive when favourable: income above budget, expense below it.
    pub fn variance(&self) -> Money {
        let budget = self.budget.unwrap_or_default();
        match self.kind {
            AccountKind::Income => self.actual - budget,
            _ => budget - self.actual,
        }
    }
}

impl Depot {
    pub fn set_budget(&mut self, account: AccountCode, m: Month, amount: Money) -> Result<()> {
        if !matches!(account_kind(account), AccountKind::Income | AccountKind::Expense) {
            fail!("account {account} is not income or expense");
        }
        self.budgets.insert((account, m), amount);
        Ok(())
    }

    /// Copies every budget of one month to another; returns how many.
    pub fn copy_budgets(&mut self, from: Month, to: Month) -> usize {
        let copies: Vec<(AccountCode, Money)> =
            self.budgets.iter().filter(|((_, m), _)| *m == from).map(|((a, _), v)| (*a, *v)).collect();
        for (a, v) in &copies {
            self.budgets.insert((*a, to), *v);
        }
        copies.len()
    }

    /// Income and expense accounts with a budget or activity in the months,
    /// in code order.
    pub fn budget_report(&self, from: Month, to: Month) -> Vec<BudgetLine> {
        let (start, end) = (from.first_day(), to.last_day());
        let mut accounts: Vec<AccountCode> = self
            .budgets
            .keys()
            .filter(|(_, m)| *m >= from && *m <= to)
            .map(|(a, _)| *a)
            .chain(self.ledger.used_accounts_between(Some(start), Some(end)))
            .filter(|a| matches!(account_kind(*a), AccountKind::Income | AccountKind::Expense))
            .collect();
        accounts.sort();
        accounts.dedup();
        accounts
            .into_iter()
            .map(|account| {
                let kind = account_kind(account);
                let budgets: Vec<Money> = self
                    .budgets
                    .iter()
                    .filter(|((a, m), _)| *a == account && *m >= from && *m <= to)
                    .map(|(_, v)| *v)
                    .collect();
                let budget = (!budgets.is_empty()).then(|| budgets.iter().copied().sum());
                let balance = self.ledger.trading_balance_between(account, Some(start), Some(end));
                let actual = if kind == AccountKind::Income { -balance } else { balance };
                BudgetLine { account, kind, budget, actual }
            })
            .collect()
    }
}
