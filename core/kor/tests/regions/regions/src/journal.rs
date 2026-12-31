use std::sync::Mutex;

pub trait Post: Send + Sync {
    fn post(&self, amount: i64);
}

pub trait Balance: Send + Sync {
    fn balance(&self) -> i64;
}

struct Journal(Mutex<Vec<i64>>);

kor::module! {
    Journal(Mutex::new(Vec::new()));

    impl Post for Journal {
        fn post(&self, amount: i64) {
            self.0.lock().unwrap().push(amount);
        }
    }

    impl Balance for Journal {
        fn balance(&self) -> i64 {
            self.0.lock().unwrap().iter().sum()
        }
    }

    impl accounting::Entries for Journal {
        fn entries(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }
}
