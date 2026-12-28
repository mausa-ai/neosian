use super::*;
use crate::store::error::MemoryError;
use std::io;
use std::sync::Barrier;

#[test]
fn a_few_are_asked_at_the_same_time_and_answers_keep_their_order() {
    // Three questions meet at the barrier: asked in turn, the first would wait forever.
    let (barrier, open) = (Barrier::new(3), AtomicUsize::new(0));
    let most = AtomicUsize::new(0);
    let questions: Vec<usize> = (0..12).collect();
    let answers = each(3, &questions, |number| -> Result<_, Error> {
        most.fetch_max(open.fetch_add(1, Relaxed) + 1, Relaxed);
        barrier.wait();
        open.fetch_sub(1, Relaxed);
        Ok(number * 2)
    });
    assert_eq!(answers.unwrap(), (0..24).step_by(2).collect::<Vec<_>>());
    assert_eq!(most.into_inner(), 3);
}

#[test]
fn the_first_failure_is_the_one_that_asking_in_turn_meets() {
    for at_once in [1, 3] {
        let asked = AtomicUsize::new(0);
        let failed = each(at_once, &[0, 1, 2, 3, 4, 5, 6, 7], |number| {
            asked.fetch_add(1, Relaxed);
            // The later failure comes first.
            std::thread::sleep(std::time::Duration::from_millis(if *number == 1 {
                30
            } else {
                0
            }));
            if [1, 2].contains(number) {
                Err(*number)
            } else {
                Ok(())
            }
        });
        assert_eq!(failed, Err(1));
        assert!(
            asked.into_inner() < 8,
            "nothing more is asked after a failure"
        );
    }
}

#[test]
fn one_refusal_leaves_the_other_answers_and_a_lost_connection_does_not() {
    let refusal = || Error::from(MemoryError::configuration("no access"));
    for at_once in [1, 3] {
        let some = answered(at_once, &[0, 1, 2], |number| {
            if *number == 1 {
                Err(refusal())
            } else {
                Ok(*number)
            }
        })
        .unwrap();
        assert!(matches!(
            some.as_slice(),
            [Ok(0), Err(Error::Memory(_)), Ok(2)]
        ));
        let none: Result<Vec<Result<(), _>>, _> = answered(at_once, &[0, 1], |_| Err(refusal()));
        assert!(matches!(none, Err(Error::Memory(error)) if error.message == "no access"));
        let asked = AtomicUsize::new(0);
        let lost: Result<Vec<Result<(), _>>, _> = answered(at_once, &[0; 30], |_| {
            asked.fetch_add(1, Relaxed);
            Err(io::Error::from(io::ErrorKind::TimedOut).into())
        });
        assert!(matches!(lost, Err(Error::Io(_))));
        assert!(
            asked.into_inner() <= at_once,
            "each more would wait as long"
        );
    }
    assert!(answered(3, &[], |_: &u8| Ok(())).unwrap().is_empty());
}
