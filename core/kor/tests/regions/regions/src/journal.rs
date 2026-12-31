use std::sync::Mutex;

pub trait Post: Send + Sync {
    fn post(&self, amount: i64);
}

pub trait Balance: Send + Sync {
    fn balance(&self) -> i64;
}

pub struct OpeningBalance(pub i64);

struct Journal {
    opening: i64,
    postings: Mutex<Vec<i64>>,
}

impl Journal {
    fn new(opening: Option<&OpeningBalance>) -> Self {
        Self {
            opening: opening.map_or(0, |value| value.0),
            postings: Mutex::new(Vec::new()),
        }
    }
}

kor::module! {
    from Journal::new;

    impl Post for Journal {
        fn post(&self, amount: i64) {
            self.postings.lock().unwrap().push(amount);
        }
    }

    impl Balance for Journal {
        fn balance(&self) -> i64 {
            self.opening + self.postings.lock().unwrap().iter().sum::<i64>()
        }
    }

    impl accounting::Entries for Journal {
        fn entries(&self) -> usize {
            self.postings.lock().unwrap().len()
        }
    }
}
