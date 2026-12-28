//! One question for each of several scopes or documents. Over a network every
//! answer costs a round trip, so a few are asked at the same time, as many as the
//! store says it takes (`State::at_once`). The answers keep the questions' order.

use crate::store::error::Error;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::thread;

/// Every answer, or the first failure in the questions' order: the same one that
/// asking in turn would meet, since a question is only left out after a failure.
pub fn each<T: Sync, R: Send, E: Send>(
    at_once: usize,
    questions: &[T],
    ask: impl Fn(&T) -> Result<R, E> + Sync,
) -> Result<Vec<R>, E> {
    if at_once.min(questions.len()) < 2 {
        return questions.iter().map(ask).collect();
    }
    let (next, failed) = (AtomicUsize::new(0), AtomicBool::new(false));
    let work = || {
        let mut answers = Vec::new();
        while !failed.load(Relaxed) {
            let number = next.fetch_add(1, Relaxed);
            let Some(question) = questions.get(number) else {
                break;
            };
            let answer = ask(question);
            failed.fetch_or(answer.is_err(), Relaxed);
            answers.push((number, answer));
        }
        answers
    };
    let mut answers: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = (0..at_once.min(questions.len()))
            .map(|_| scope.spawn(work))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    });
    answers.sort_by_key(|(number, _)| *number);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

/// An answer for each question, a refused one as its error; the first refusal
/// where nothing else was answered. A source that cannot be reached at all ends it:
/// each further question would only wait for the same.
pub fn answered<T: Sync, R: Send>(
    at_once: usize,
    questions: &[T],
    ask: impl Fn(&T) -> Result<R, Error> + Sync,
) -> Result<Vec<Result<R, Error>>, Error> {
    let mut answers = each(at_once, questions, |question| match ask(question) {
        Err(error @ Error::Io(_)) => Err(error),
        answer => Ok(answer),
    })?;
    if answers.iter().all(Result::is_err) && !answers.is_empty() {
        return Err(answers
            .swap_remove(0)
            .err()
            .expect("every answer is a refusal"));
    }
    Ok(answers)
}

#[cfg(test)]
mod tests;
