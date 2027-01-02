//! Why an online game is over, in words for the person at the screen.

use crate::address::Address;
use crate::packet::{Difference, Problem, Refusal};
use crate::report::DriftReport;
use crate::transport::Trouble;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum EndReason {
    /// The player here left.
    YouLeft,
    /// Nobody answered at the typed address.
    NoAnswer(Address),
    /// There's no way to whoever has opened a match with the code.
    CodeLeadsNowhere(Trouble),
    Refused(Refusal),
    /// The one who opened the match went away before it started.
    Closed,
    /// The match didn't start. Names stand in the same order as in the plan.
    NotStarted {
        problem: Problem,
        machines: Vec<String>,
        you: usize,
    },
    /// The match that was handed out can't be played.
    BadSetup(String),
    /// The others lost the connection to this machine and play on without it.
    Dropped,
    /// Everybody else is gone, and nobody came back.
    Alone,
    /// Nobody in the match that we wanted back into answers.
    NobodyThere,
    /// That match is over.
    MatchIsOver,
    /// The games drifted apart.
    Drifted(Box<DriftReport>),
    /// A mistake in this program.
    Bug(String),
}

impl fmt::Display for EndReason {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            EndReason::YouLeft => write!(f, "You left the match."),
            EndReason::NoAnswer(Address::Ip(address)) => write!(
                f,
                "Nobody answers at {address}. Is the match open, and is the address right?"
            ),
            EndReason::NoAnswer(Address::Key(_)) => {
                write!(f, "Whoever has that code has no open match right now.")
            }
            EndReason::CodeLeadsNowhere(trouble) => write_trouble(f, *trouble),
            EndReason::Refused(why) => write_refusal(f, why),
            EndReason::Closed => write!(f, "The player who opened the match is gone."),
            EndReason::NotStarted { problem, machines, you } => {
                write_problem(f, problem, machines, *you)
            }
            EndReason::BadSetup(problem) => write!(f, "The match can't start: {problem}."),
            EndReason::Dropped => {
                write!(f, "The others lost the connection to you and play on without you.")
            }
            EndReason::Alone => write!(f, "Nobody else is in the match anymore."),
            EndReason::NobodyThere => write!(f, "Nobody from that match answers anymore."),
            EndReason::MatchIsOver => write!(f, "That match is over."),
            EndReason::Drifted(report) => write!(f, "{report}"),
            EndReason::Bug(what) => write!(f, "The match stopped because of a bug: {what}"),
        }
    }
}

fn write_trouble(f: &mut fmt::Formatter, trouble: Trouble) -> fmt::Result {
    f.write_str(match trouble {
        Trouble::Offline => {
            "This computer doesn't get through to the internet, and a code needs that. Friends in \
             the same network can type the address instead."
        }
        Trouble::Unknown => {
            "Nobody has a match open with that code. Is every letter right, and is the match open?"
        }
        Trouble::Silent | Trouble::Looking => {
            "Nobody answers to that code anymore. Is the match still open?"
        }
    })
}

fn write_refusal(f: &mut fmt::Formatter, why: &Refusal) -> fmt::Result {
    match why {
        Refusal::Full { seats } => write!(f, "The match is full. It has {seats} places."),
        Refusal::Build { name, build } => {
            write!(f, "{name} has another version of the game: {build}. Everyone needs the same.")
        }
        Refusal::Data { name } => write!(
            f,
            "Your data files differ from the ones {name} has. Everyone needs the same data folder."
        ),
        Refusal::Rules { name } => write!(
            f,
            "Your game plays by other rules than the one {name} has. Everyone needs the same build."
        ),
        Refusal::Running => write!(f, "That match has already begun."),
        Refusal::OtherFormat => {
            write!(f, "The other side has another version of the game. Everyone needs the same.")
        }
    }
}

fn write_problem(
    f: &mut fmt::Formatter,
    problem: &Problem,
    machines: &[String],
    you: usize,
) -> fmt::Result {
    let name = |i: usize| match machines.get(i) {
        Some(_) if i == you => "you",
        Some(name) => name,
        None => "somebody",
    };
    write!(f, "The match didn't start: ")?;
    match problem {
        Problem::Different { machines: [a, b], what } => {
            let what = match what {
                Difference::Build => "versions of the game",
                Difference::Data => "data files",
                Difference::Setup => "match setups",
                Difference::Rules => "results in a short trial match, so their builds differ",
            };
            write!(f, "{} and {} have different {what}.", name(*a), name(*b))
        }
        Problem::CantReach { pairs } => {
            let pairs = pairs.iter().map(|[a, b]| format!("{} and {}", name(*a), name(*b)));
            let pairs = pairs.collect::<Vec<_>>().join(", ");
            write!(
                f,
                "no connection between {pairs}. Everybody has to reach everybody. With the code \
                 that works from anywhere, and with an address mostly in one network."
            )
        }
        Problem::Left { machine } => write!(f, "{} left.", name(*machine)),
    }
}
