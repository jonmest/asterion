struct Account {
    owner: String,
    balance: i64,
    payments: i64,
    largest: i64,
    is_open: bool,
}

fn paid(account: Account, amount: i64) -> Account {
    Account {
        balance: account.balance + amount,
        payments: account.payments + 1,
        largest: account.largest.max(amount),
        ..account
    }
}

fn after_all(size: i64) -> Account {
    let start = Account {
        owner: "Ada".to_owned(),
        balance: 0,
        payments: 0,
        largest: 0,
        is_open: true,
    };
    (0..size).fold(start, |account, number| paid(account, number % 1000))
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let account = after_all(size);
        format!(
            "{}/{}/{}/{}/{}",
            account.owner, account.balance, account.payments, account.largest, account.is_open
        )
    });
}
