use sqlite;
use std::fs;

pub struct UserBase {
    conn: sqlite::Connection,
}

#[derive(Debug)]
pub enum UBaseErr {
    DbErr(sqlite::Error),
}

impl From<sqlite::Error> for UBaseErr {
    fn from(e: sqlite::Error) -> Self {
        UBaseErr::DbErr(e)
    }
}

impl UserBase {
    // db for each test
    pub fn new(db_name: &str) -> Self {
        let path = format!("data/{}.db", db_name);

        // clean db
        let _ = fs::remove_file(&path);

        let conn = sqlite::open(&path).unwrap();

        let ub = UserBase { conn };
        ub.init_db().unwrap();
        ub
    }

    fn init_db(&self) -> Result<(), UBaseErr> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS users (
                u_name TEXT PRIMARY KEY,
                p_word TEXT,
                balance INTEGER
            );",
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS transactions (
                u_from TEXT,
                u_to TEXT,
                t_date TEXT,
                t_amount INTEGER
            );",
        )?;

        Ok(())
    }

    pub fn add_user(&self, u_name: &str, p_word: &str) -> Result<(), UBaseErr> {
        let mut st = self.conn.prepare(
            "INSERT OR IGNORE INTO users (u_name, p_word, balance)
             VALUES (?, ?, 1000);",
        )?;

        st.bind((1, u_name))?;
        st.bind((2, p_word))?;
        st.next()?;

        Ok(())
    }

    pub fn get_balance(&self, u_name: &str) -> Result<i64, UBaseErr> {
        let mut st = self.conn.prepare(
            "SELECT balance FROM users WHERE u_name = ?;",
        )?;

        st.bind((1, u_name))?;

        if let sqlite::State::Row = st.next()? {
            return Ok(st.read(0)?);
        }

        Err(UBaseErr::DbErr(sqlite::Error {
            code: None,
            message: Some("User not found".into()),
        }))
    }

    pub fn pay(&self, u_from: &str, u_to: &str, amount: i64) -> Result<(), UBaseErr> {
        let balance = self.get_balance(u_from)?;

        if balance < amount {
            return Err(UBaseErr::DbErr(sqlite::Error {
                code: None,
                message: Some("Insufficient funds".into()),
            }));
        }

        self.conn.execute(
            &format!(
                "UPDATE users SET balance = balance - {} WHERE u_name = '{}';",
                amount, u_from
            ),
        )?;

        self.conn.execute(
            &format!(
                "UPDATE users SET balance = balance + {} WHERE u_name = '{}';",
                amount, u_to
            ),
        )?;

        self.conn.execute(
            &format!(
                "INSERT INTO transactions VALUES ('{}','{}',datetime('now'),{});",
                u_from, u_to, amount
            ),
        )?;

        Ok(())
    }

    pub fn get_transactions_history(&self, u_name: &str) -> Result<(), UBaseErr> {
        let mut st = self.conn.prepare(
            "SELECT u_from, u_to, t_date, t_amount
             FROM transactions
             WHERE u_from = ? OR u_to = ?;",
        )?;

        st.bind((1, u_name))?;
        st.bind((2, u_name))?;

        loop {
            match st.next() {
                Ok(sqlite::State::Row) => {
                    let from: String = st.read(0)?;
                    let to: String = st.read(1)?;
                    let date: String = st.read(2)?;
                    let amount: i64 = st.read(3)?;

                    if to == u_name {
                        println!("{} received ${} from {} on {}", u_name, amount, from, date);
                    } else {
                        println!("{} sent ${} to {} on {}", u_name, amount, to, date);
                    }
                }
                Ok(sqlite::State::Done) => break,
                Err(_) => break,
            }
        }

        Ok(())
    }
}

fn main() {
    fs::create_dir_all("data").unwrap();
    let _ub = UserBase::new("main");
    println!("Bank app");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str) -> UserBase {
        fs::create_dir_all("data").unwrap();
        let path = format!("data/{}.db", name);
        let _ = fs::remove_file(&path);
        UserBase::new(name)
    }

    #[test]
    fn test_transaction_history() {
        let ub = setup("history_test");

        ub.add_user("Matt", "pw").unwrap();
        ub.add_user("Jim", "pw").unwrap();

        ub.pay("Jim", "Matt", 100).unwrap();
        ub.pay("Matt", "Jim", 50).unwrap();

        assert!(ub.get_transactions_history("Matt").is_ok());
    }

    #[test]
    fn test_pay_success() {
        let ub = setup("pay_success_test");

        ub.add_user("A", "pw").unwrap();
        ub.add_user("B", "pw").unwrap();

        ub.pay("A", "B", 200).unwrap();

        assert_eq!(ub.get_balance("A").unwrap(), 800);
    }

    #[test]
    fn test_pay_fail() {
        let ub = setup("pay_fail_test");

        ub.add_user("C", "pw").unwrap();
        ub.add_user("D", "pw").unwrap();

        assert!(ub.pay("C", "D", 2000).is_err());
    }
}