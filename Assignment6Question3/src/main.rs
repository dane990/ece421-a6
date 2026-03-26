use std::env;
use std::fs;
use std::io::{self, Write};

use sqlite;

use argon2::{
    Argon2,
    PasswordHash,
    PasswordHasher,
    PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};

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
    pub fn new(db_name: &str) -> Self {
        fs::create_dir_all("data").unwrap();

        let path = format!("data/{}.db", db_name);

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

    // create user and hash password
    pub fn add_user(&self, u: &str, p: &str) -> Result<(), UBaseErr> {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();

        let hash = argon2
            .hash_password(p.as_bytes(), &salt)
            .unwrap()
            .to_string();

        let mut st = self.conn.prepare(
            "INSERT OR IGNORE INTO users (u_name, p_word, balance)
             VALUES (?, ?, 1000);",
        )?;

        st.bind((1, u))?;
        st.bind((2, hash.as_str()))?;
        st.next()?;

        Ok(())
    }

    fn check_password(&self, user: &str, pw: &str) -> Result<(), UBaseErr> {
        let mut st = self.conn.prepare(
            "SELECT p_word FROM users WHERE u_name = ?;",
        )?;

        st.bind((1, user))?;

        if let sqlite::State::Row = st.next()? {
            let stored_hash: String = st.read(0)?;

            let parsed_hash = PasswordHash::new(&stored_hash).unwrap();
            let argon2 = Argon2::default();

            if argon2.verify_password(pw.as_bytes(), &parsed_hash).is_ok() {
                return Ok(());
            }
        }

        Err(UBaseErr::DbErr(sqlite::Error {
            code: None,
            message: Some("Authentication failed".into()),
        }))
    }

    pub fn get_balance(&self, user: &str, pw: &str) -> Result<i64, UBaseErr> {
        self.check_password(user, pw)?;

        let mut st = self.conn.prepare(
            "SELECT balance FROM users WHERE u_name = ?;",
        )?;

        st.bind((1, user))?;

        if let sqlite::State::Row = st.next()? {
            return Ok(st.read(0)?);
        }

        Err(UBaseErr::DbErr(sqlite::Error {
            code: None,
            message: Some("User not found".into()),
        }))
    }

    pub fn pay(&self, from: &str, to: &str, amount: i64, pw: &str) -> Result<(), UBaseErr> {
        self.check_password(from, pw)?;

        let mut st = self.conn.prepare(
            "SELECT balance FROM users WHERE u_name = ?;",
        )?;
        st.bind((1, from))?;

        if let sqlite::State::Row = st.next()? {
            let balance: i64 = st.read(0)?;
            if balance < amount {
                return Err(UBaseErr::DbErr(sqlite::Error {
                    code: None,
                    message: Some("Insufficient funds".into()),
                }));
            }
        }

        // deduct
        let mut st1 = self.conn.prepare(
            "UPDATE users SET balance = balance - ? WHERE u_name = ?;",
        )?;
        st1.bind((1, amount))?;
        st1.bind((2, from))?;
        st1.next()?;

        // add
        let mut st2 = self.conn.prepare(
            "UPDATE users SET balance = balance + ? WHERE u_name = ?;",
        )?;
        st2.bind((1, amount))?;
        st2.bind((2, to))?;
        st2.next()?;

        // transaction log
        let mut st3 = self.conn.prepare(
            "INSERT INTO transactions VALUES (?, ?, datetime('now'), ?);",
        )?;
        st3.bind((1, from))?;
        st3.bind((2, to))?;
        st3.bind((3, amount))?;
        st3.next()?;

        Ok(())
    }
}

fn ask_password() -> String {
    print!("Please input your password:\n");
    io::stdout().flush().unwrap();

    let mut pw = String::new();
    io::stdin().read_line(&mut pw).unwrap();
    pw.trim().to_string()
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let db = UserBase::new("main");

    if args.len() < 2 {
        println!("Missing command");
        return;
    }

    match args[1].as_str() {

        "new" => {
            if args.len() < 4 {
                println!("Usage: new <user> <pass>");
                return;
            }

            let u = &args[2];
            let p = &args[3];

            println!("Adding user {} with password {}…", u, p);

            db.add_user(u, p).unwrap();

            println!("Operation done successfully!");
        }

        "transfer" => {
            if args.len() < 5 {
                println!("Usage: transfer <from> <to> <amount>");
                return;
            }

            let from = &args[2];
            let to = &args[3];
            let amount: i64 = args[4].parse().unwrap();

            let pw = ask_password();

            println!("Sending money from {} to {}...", from, to);

            match db.pay(from, to, amount, &pw) {
                Ok(_) => println!("Operation done successfully!"),
                Err(e) => println!("Error: {:?}", e),
            }
        }

        "balance" => {
            if args.len() < 3 {
                println!("Usage: balance <user>");
                return;
            }

            let user = &args[2];
            let pw = ask_password();

            match db.get_balance(user, &pw) {
                Ok(b) => {
                    println!("Balance is ${}", b);
                    println!("Operation done successfully!");
                }
                Err(e) => println!("Error: {:?}", e),
            }
        }

        _ => {
            println!("Unknown command");
        }
    }
}