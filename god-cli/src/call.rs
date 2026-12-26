//! The engine called from another language, in the process that asks.
//!
//! **To start a program costs more than most answers do**: 7 ms from R and 2.4 from Python
//! (2026-12-26), where writing the query takes a tenth of one. So the same engine is built as a
//! library beside the program, with two functions that C, and so R, Python and Julia, can call.
//!
//! **Nothing here may stop the process it is called in.** The program could overflow its stack or
//! panic and the host would read that it failed; here R would go down with it. So a question is
//! answered on a thread of its own, with a stack no sentence it takes can fill, a panic ends that
//! thread alone, and a text longer than [`LONGEST`] is not taken. Each of those says
//! [`ASK_THE_PROGRAM`], and the host does.
//!
//! No thread is kept between two questions, so a process that forks, as R's `mclapply` and
//! Python's `multiprocessing` do, finds nothing here half done.

use std::panic::AssertUnwindSafe;

/// The status of a question that the library leaves to the program.
pub const ASK_THE_PROGRAM: i32 = -1;

/// The longest text taken, in bytes, of a sentence or of one argument that holds one. How deep
/// a sentence can nest is bounded by how long it is.
const LONGEST: usize = 128 * 1024;

/// The stack a question is answered on, which is only address space until it is used. A level of
/// nesting takes about 3 KB of it, and 4.4 inside a function (measured 2026-12-26), so the longest
/// text, nested at every second character, fills less than half.
const STACK: usize = 512 * 1024 * 1024;

/// An answer, as C reads it. `out` and `err` are UTF-8, with no nought at the end.
#[repr(C)]
#[derive(Debug)]
pub struct GodAnswer {
    pub out: *mut u8,
    pub out_len: usize,
    pub err: *mut u8,
    pub err_len: usize,
    /// The program's exit code, or [`ASK_THE_PROGRAM`].
    pub status: i32,
}

/// Answer the command line in `request`: `count` arguments, each ended by a nought, and after
/// them what the program would read from stdin.
///
/// # Safety
///
/// `request` is `len` bytes that can be read, and `answer` can be written. What is written there
/// is given back once to [`god_engine_release`].
#[no_mangle]
pub unsafe extern "C" fn god_engine_answer(count: usize, request: *const u8, len: usize, answer: *mut GodAnswer) {
    let request = std::slice::from_raw_parts(request, len);
    let said = split(count, request).and_then(|(args, input)| on_a_thread(args, input));
    answer.write(match said {
        Some(said) => {
            let (out, out_len) = handed_over(said.out);
            let (err, err_len) = handed_over(said.err);
            GodAnswer { out, out_len, err, err_len, status: i32::from(said.status) }
        }
        None => {
            let nothing = std::ptr::null_mut();
            GodAnswer { out: nothing, out_len: 0, err: nothing, err_len: 0, status: ASK_THE_PROGRAM }
        }
    });
}

/// Give back what [`god_engine_answer`] wrote.
///
/// # Safety
///
/// `answer` is one it wrote, not given back before.
#[no_mangle]
pub unsafe extern "C" fn god_engine_release(answer: *mut GodAnswer) {
    let answer = &mut *answer;
    for (text, len) in [(&mut answer.out, answer.out_len), (&mut answer.err, answer.err_len)] {
        let text = std::mem::replace(text, std::ptr::null_mut());
        if !text.is_null() {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(text, len)));
        }
    }
}

fn handed_over(text: String) -> (*mut u8, usize) {
    let text = text.into_bytes().into_boxed_slice();
    let len = text.len();
    (Box::into_raw(text).cast::<u8>(), len)
}

/// The arguments and the input, or `None` where this is not a request the library takes.
fn split(count: usize, request: &[u8]) -> Option<(Vec<String>, String)> {
    let mut left = request;
    let mut args = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let end = left.iter().position(|byte| *byte == 0)?;
        args.push(std::str::from_utf8(&left[..end]).ok()?.to_string());
        left = &left[end + 1..];
    }
    // A pipeline can be an argument, and nothing else a launcher sends can nest.
    let sentence = args.iter().filter(|arg| arg.contains(" then ")).map(String::len).max().unwrap_or(0);
    if left.len().max(sentence) > LONGEST {
        return None;
    }
    Some((args, std::str::from_utf8(left).ok()?.to_string()))
}

fn on_a_thread(args: Vec<String>, input: String) -> Option<crate::Answer> {
    let work = move || {
        std::panic::catch_unwind(AssertUnwindSafe(|| crate::answer(&args, || Ok(input)))).ok()
    };
    std::thread::Builder::new().name("god".into()).stack_size(STACK).spawn(work).ok()?.join().ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(args: &[&str], input: &str) -> crate::Answer {
        let mut request = Vec::new();
        for arg in args {
            request.extend(arg.as_bytes());
            request.push(0);
        }
        request.extend(input.as_bytes());
        let mut answer = std::mem::MaybeUninit::<GodAnswer>::uninit();
        unsafe {
            god_engine_answer(args.len(), request.as_ptr(), request.len(), answer.as_mut_ptr());
            let mut answer = answer.assume_init();
            let read = |text: *mut u8, len: usize| {
                if text.is_null() { String::new() } else { String::from_utf8(std::slice::from_raw_parts(text, len).to_vec()).unwrap() }
            };
            let said = crate::Answer { out: read(answer.out, answer.out_len), err: read(answer.err, answer.err_len), status: answer.status as u8 };
            god_engine_release(&mut answer);
            assert!(answer.out.is_null() && answer.err.is_null());
            said
        }
    }

    #[test]
    fn a_question_is_answered_as_the_program_answers_it() {
        for (args, input) in [
            (vec!["--columns", "a:number"], "t then sort [a]"),
            (vec!["--columns", "a:number"], "t then sort [b]"),
            (vec!["--columns", "a:number", "--places", "--any-order"], "t then keep where [a] > 1"),
            (vec!["--vocabulary"], ""),
            (vec!["--no-such-option"], ""),
            (vec!["--needs"], ""),
        ] {
            let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            assert_eq!(ask(&args, input), crate::answer(&owned, || Ok(input.to_string())), "{args:?}");
        }
        assert_eq!(ask(&["--columns", "a:number"], "t then sort [b]").status, 2);
    }

    /// A sentence nested as deep as nobody writes one is answered or refused, and neither is the
    /// end of the process.
    #[test]
    fn a_deep_sentence_is_answered() {
        for (open, middle, close) in [("(", "[a]", ")"), ("-(", "[a]", ")"), ("not ", "([a] > 1)", ""), ("1+", "[a]", ""), ("round_above(", "[a]", ")")] {
            let value = open.repeat(1000) + middle + &close.repeat(1000);
            let sentence = if open == "not " { format!("t then keep where {value}") } else { format!("t then add [b] as {value}") };
            for way in [&["--columns", "a:number"][..], &["--columns", "a:number", "--as", "dplyr"], &["--columns", "a:number", "--draw", "text"]] {
                assert_ne!(ask(way, &sentence).status, ASK_THE_PROGRAM as u8, "{open} {way:?}");
            }
        }
    }

    #[test]
    fn what_is_not_taken_is_left_to_the_program() {
        let long = format!("t then keep where {}", "[a] is 1 or ".repeat(LONGEST / 12 + 1) + "[a] is 1");
        assert_eq!(ask(&["--columns", "a:number"], &long).status, ASK_THE_PROGRAM as u8);
        assert_eq!(ask(&["--columns", "a:number", &long], "").status, ASK_THE_PROGRAM as u8);
        // An argument the request does not hold, and a text that is not UTF-8.
        let mut answer = std::mem::MaybeUninit::<GodAnswer>::uninit();
        for (count, request) in [(1, &b"--needs"[..]), (0, &b"\xff\xfe"[..])] {
            let answer = unsafe {
                god_engine_answer(count, request.as_ptr(), request.len(), answer.as_mut_ptr());
                answer.assume_init_mut()
            };
            assert_eq!(answer.status, ASK_THE_PROGRAM);
        }
    }
}
