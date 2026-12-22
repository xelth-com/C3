//! The GitHub requests as decisions (row C6 with note g, the third column of section 7's table,
//! rulings R49-R51, R55 of `.collab/votes-b/github.md`): `c3 arena --confirm-github` sends `link` and
//! then asks `link_status` in turns, `c3 arena --forget-github` sends `unlink`. The command in `crates/c3`
//! reads, sends, waits and says what these functions answer; no clock is read here.

use c3_votes::{AnswerClass, Code, Confirmed, LinkState};

use crate::rows::{not_allowed, usable, KeyRef, KeyView, NotAllowed, RunFacts};

/// The wait before each question of `--confirm-github`, in seconds (R51).
pub const TURN: u64 = 5;
/// So many seconds after the confirmed answer to `link` nothing more is asked (R51).
pub const WAIT_MAX: u64 = 600;

// ------------------------------------------------------------------------------------------- C6

/// Why row C6 refuses (R49, reasons 1 to 7; reason 8 is a `make` that failed, no decision of the row).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A deletion is on its way - whatever the run is.
    Retiring,
    /// The run is not allowed.
    Run(NotAllowed),
    /// The key file holds no key or cannot be read now, or the read did not get the lock (E1, R12).
    KeyUnusable,
    /// The active key names this other intake.
    OtherIntake(String),
}

/// What a GitHub command does on one key-state read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C6 {
    /// Nothing is sent and no key is made; the command ends nonzero.
    Refused(Refused),
    /// No key and an allowed run: `make`, then again from the state the files show.
    Make,
    /// The request is signed with this usable active key and goes to its intake.
    Go(KeyRef),
}

/// Row C6 on one read. The first reason of R49 that holds is the one given.
pub fn c6(view: &KeyView, facts: &RunFacts, run_intake: &str) -> C6 {
    if let KeyView::Retiring(_) = view {
        return C6::Refused(Refused::Retiring);
    }
    if let Some(why) = not_allowed(facts) {
        return C6::Refused(Refused::Run(why));
    }
    match view {
        KeyView::None => C6::Make,
        KeyView::Active(k) if usable(view, run_intake).is_some() => C6::Go(k.clone()),
        KeyView::Active(k) => C6::Refused(Refused::OtherIntake(k.intake.clone())),
        KeyView::Retiring(_) => C6::Refused(Refused::Retiring),
        KeyView::NoKey(_) | KeyView::Failed => C6::Refused(Refused::KeyUnusable),
    }
}

// ----------------------------------------------------------------------------------- the answers

/// Which of the three GitHub requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ask {
    /// `link`.
    Link,
    /// `link_status`.
    LinkStatus,
    /// `unlink`.
    Unlink,
}

/// What a command says when an answer ends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Says {
    /// `link_status`: the attempt was confirmed.
    Confirmed,
    /// `link`, `409`: this key was confirmed before.
    AlreadyConfirmed,
    /// `link_status`: the attempt was replaced, unlinked or ran out.
    Gone,
    /// `link`, `404`: this intake offers no GitHub confirmation.
    NotOffered,
    /// `429` to `link` or `unlink`.
    TryLater,
    /// `400`, `401`, `403`, `413`.
    RefusedForGood,
    /// Anything else to `link` or `unlink`.
    NotConfirmed,
    /// `unlink` was confirmed.
    Unlinked,
}

impl Says {
    /// Whether the command ends zero (R54).
    pub fn zero(self) -> bool {
        matches!(
            self,
            Says::Confirmed | Says::AlreadyConfirmed | Says::Unlinked
        )
    }
}

/// What a GitHub command does after an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    /// A confirmed `link`: say the code and the address, then the turns ([`Turns`]).
    Turns {
        /// The code to type.
        code: Code,
        /// The hub's page, as the answer names it.
        url: String,
        /// Seconds the code is good for.
        expires_in: u64,
    },
    /// The question is asked again at the next turn.
    Again,
    /// `410`: C7 for the key that signed the request; the command ends nonzero whatever C7 did.
    Retire,
    /// The command ends.
    End(Says),
}

/// Section 7's table, the column of row C6. A confirmed answer of another kind of request is
/// "anything else".
pub fn after(ask: Ask, class: &AnswerClass) -> After {
    match (ask, class) {
        (_, AnswerClass::Gone) => After::Retire,
        (_, AnswerClass::RefusedForGood(_)) => After::End(Says::RefusedForGood),
        (
            Ask::Link,
            AnswerClass::Confirmed(Confirmed::Link {
                code,
                url,
                expires_in,
            }),
        ) => After::Turns {
            code: *code,
            url: url.clone(),
            expires_in: *expires_in,
        },
        (Ask::Link, AnswerClass::Conflict) => After::End(Says::AlreadyConfirmed),
        (Ask::Link, AnswerClass::NotFound) => After::End(Says::NotOffered),
        (Ask::Unlink, AnswerClass::Confirmed(Confirmed::Unlink)) => After::End(Says::Unlinked),
        (Ask::Link | Ask::Unlink, AnswerClass::TooMany { .. }) => After::End(Says::TryLater),
        (Ask::Link | Ask::Unlink, _) => After::End(Says::NotConfirmed),
        (Ask::LinkStatus, AnswerClass::Confirmed(Confirmed::LinkStatus(state))) => match state {
            LinkState::Pending => After::Again,
            LinkState::Confirmed => After::End(Says::Confirmed),
            LinkState::Gone => After::End(Says::Gone),
        },
        (Ask::LinkStatus, _) => After::Again,
    }
}

// ------------------------------------------------------------------------------------- the turns

/// What a turn of `--confirm-github` does once its wait of [`TURN`] seconds is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Send `link_status`; its answer is handled by [`after`].
    Ask,
    /// Ten minutes have passed: the command ends nonzero and sends nothing more.
    TimedOut,
}

/// The turns of R51: wait [`TURN`] seconds, then [`Turns::turn`], again and again. The time is given, in
/// whole seconds since the confirmed answer to `link` was received; it is looked at before a question
/// alone, so an answer that comes later is still handled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turns {
    asked: u32,
}

impl Turns {
    /// The next turn, its wait over, `elapsed` seconds after the answer to `link`.
    pub fn turn(&mut self, elapsed: u64) -> Turn {
        if elapsed >= WAIT_MAX {
            return Turn::TimedOut;
        }
        self.asked = self.asked.saturating_add(1);
        Turn::Ask
    }

    /// How many questions were asked.
    pub fn asked(&self) -> u32 {
        self.asked
    }
}
