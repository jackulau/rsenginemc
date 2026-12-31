//! Zero-dependency WebAssembly C ABI for RSEngineMC Studio (Chrome, Firefox, Safari, Node.js).
//! Exposes the full Rust simulation, Time-Travel, Sub-Tick Causal Backtrace, Compiled Redstone JIT,
//! Storage-Tech, Formal Verification (SAT/FSM/LTL/Hazards/Tileability), and Hill-Climbing engine!

use std::cell::RefCell;

use crate::rpc::RpcState;

thread_local! {
    static STATE: RefCell<RpcState> = RefCell::new(RpcState::new());
    static LAST_RESULT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[no_mangle]
pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            drop(Vec::from_raw_parts(ptr, 0, len));
        }
    }
}

/// Execute any RSEngineMC JSON-RPC request (`{"id":1,"method":"...","params":{...}}`)
/// and return a pointer to the UTF-8 JSON response bytes (length available via `rpc_result_len()`).
/// Streams JSON directly into the reusable `LAST_RESULT` buffer (zero intermediate copy!).
#[no_mangle]
pub extern "C" fn rpc_call(ptr: *const u8, len: usize) -> *const u8 {
    let input = if ptr.is_null() || len == 0 {
        "{}"
    } else {
        unsafe {
            let slice = std::slice::from_raw_parts(ptr, len);
            std::str::from_utf8(slice).unwrap_or("{}")
        }
    };
    let resp = STATE.with(|st| st.borrow_mut().handle_line(input));
    LAST_RESULT.with(|buf| {
        let mut b = buf.borrow_mut();
        b.clear();
        resp.write_to(&mut b);
        b.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn rpc_result_len() -> usize {
    LAST_RESULT.with(|buf| buf.borrow().len())
}
