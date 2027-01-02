#[cfg(not(target_arch = "wasm32"))]
pub use native::errands;
#[cfg(not(target_arch = "wasm32"))]
pub use std::thread::{JoinHandle, ScopedJoinHandle, available_parallelism, scope, sleep, spawn};

#[cfg(target_arch = "wasm32")]
pub use browser::{JoinHandle, ScopedJoinHandle, available_parallelism, errands, next, scope, sleep, spawn};

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::thread::{JoinHandle, spawn};

    pub fn errands<A: Send + 'static, T: 'static>(_: u32, work: fn(A) -> T, all: Vec<A>, mut back: impl FnMut(T) + Send + 'static) -> JoinHandle<()> {
        spawn(move || all.into_iter().for_each(|one| back(work(one))))
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::num::NonZeroUsize;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::thread::Result;
    use std::time::Duration;

    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use wasm_bindgen::prelude::*;

    thread_local! {
        static WAITING: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
    }

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = tenthsHire)]
        fn hire(rank: u32, run: usize, work: usize, one: Vec<u8>, done: JsValue);
    }

    pub fn errands<A, T>(rank: u32, work: fn(A) -> T, all: Vec<A>, back: impl FnMut(T) + 'static) -> JoinHandle<()>
    where
        A: Serialize + DeserializeOwned + 'static,
        T: Serialize + DeserializeOwned + 'static,
    {
        let back = Rc::new(RefCell::new(back));
        for one in all {
            let back = back.clone();
            let done = Closure::once_into_js(move |made: Vec<u8>| (back.borrow_mut())(unpack(&made)));
            hire(rank, run::<A, T> as fn(usize, &[u8]) -> Vec<u8> as usize, work as usize, pack(&one), done);
        }
        JoinHandle(Arc::default())
    }

    fn pack(one: &impl Serialize) -> Vec<u8> {
        postcard::to_allocvec(one).expect("everything in an errand can be packed")
    }

    fn unpack<T: DeserializeOwned>(bytes: &[u8]) -> T {
        postcard::from_bytes(bytes).expect("packed by the same build")
    }

    fn run<A: DeserializeOwned, T: Serialize>(work: usize, one: &[u8]) -> Vec<u8> {
        let work: fn(A) -> T = unsafe { std::mem::transmute(work) };
        pack(&work(unpack(one)))
    }

    #[wasm_bindgen]
    pub fn errand(run: usize, work: usize, one: &[u8]) -> Vec<u8> {
        let run: fn(usize, &[u8]) -> Vec<u8> = unsafe { std::mem::transmute(run) };
        run(work, one)
    }

    pub struct JoinHandle<T>(Arc<Mutex<Option<T>>>);

    impl<T> JoinHandle<T> {
        pub fn is_finished(&self) -> bool {
            self.0.lock().unwrap().is_some()
        }

        pub fn join(self) -> Result<T> {
            loop {
                if let Some(done) = self.0.lock().unwrap().take() {
                    return Ok(done);
                }
                next();
            }
        }
    }

    pub fn spawn<T: 'static>(work: impl FnOnce() -> T + 'static) -> JoinHandle<T> {
        let place = Arc::new(Mutex::new(None));
        let out = place.clone();
        WAITING.with_borrow_mut(|all| all.push(Box::new(move || *out.lock().unwrap() = Some(work()))));
        JoinHandle(place)
    }

    pub fn next() {
        if let Some(work) = WAITING.with_borrow_mut(Vec::pop) {
            work();
        }
    }

    pub struct ScopedJoinHandle<T>(T);

    impl<T> ScopedJoinHandle<T> {
        pub fn join(self) -> Result<T> {
            Ok(self.0)
        }
    }

    pub struct Scope;

    impl Scope {
        pub fn spawn<T>(&self, work: impl FnOnce() -> T) -> ScopedJoinHandle<T> {
            ScopedJoinHandle(work())
        }
    }

    pub fn scope<T>(all: impl FnOnce(&Scope) -> T) -> T {
        all(&Scope)
    }

    pub fn sleep(_: Duration) {}

    pub fn available_parallelism() -> std::io::Result<NonZeroUsize> {
        Ok(NonZeroUsize::MIN)
    }
}
