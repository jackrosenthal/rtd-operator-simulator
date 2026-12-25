//! What the operator does for each duty on the list.

use rtd_ops::dispatch::{Canned, Message, Topic};
use rtd_ops::input::{Action, Sign};

use super::Sim;

/// The next action toward a duty, or `None` when the duty takes more than a
/// button, e.g., loading bags.
pub fn action(sim: &Sim, duty: &str) -> Option<Action> {
    let list = &sim.ops.inspection;
    Some(match duty {
        "Sign in" | "Be at the relief point" => Action::SignIn,
        "Read the train orders" => Action::ReadOrders,
        "Inspect the train from the ground" | "Walk around the vehicle" => Action::WalkAround,
        "Complete the pre-trip inspection" => {
            let item = list.list.items().find(|i| !list.is_checked(&i.id))?;
            Action::Inspect(item.id.clone())
        }
        "Take the defects to the mechanic" => {
            Action::ResolveDefect(list.unsafe_to_pull_out().first()?.id.clone())
        }
        "Log on to the terminal" => Action::LogOn {
            employee: sim.ops.setup.assignment.employee.clone(),
            block: sim.ops.piece().block.clone(),
        },
        "Program the farebox" => Action::ProgramFarebox,
        "Take the vehicle over" | "Hand the vehicle over" => Action::ChangeOperator,
        "Set the sign for the first trip" | "Set the sign for the next trip" => {
            let t = sim.trip_plan()?;
            Action::SetSign(Sign::Trip {
                route: t.route.clone(),
                headsign: t.headsign.clone(),
            })
        }
        "Show the garage sign" => Action::SetSign(Sign::Garage),
        "Walk through the vehicle" => Action::SweepInterior,
        "Turn in the inspection report" => Action::SubmitInspectionReport,
        "File the accident report" => Action::FileAccidentReport,
        "Hand out witness cards" => Action::HandOutWitnessCards,
        "Exchange information with the other driver" => Action::ExchangeInformation,
        "Sign out" => Action::SignOut,
        "Brief the relief operator" => Action::BriefRelief,
        "Log off" => Action::LogOff,
        "Send No Relief Operator, and wait three minutes" => {
            Action::Send(Message::Canned(Canned::NoRelief))
        }
        "Send message 8 if the pressure stays low" | "Send message 8 about the tire" => {
            Action::Send(Message::Canned(Canned::MechanicalOutOfService))
        }
        "Rope the spill off with caution tape" => Action::RopeOff,
        "Call dispatch about the blood" => Action::Send(Message::RequestToTalk(Some(Topic::Blood))),
        "Call dispatch about the spill" => Action::Send(Message::RequestToTalk(Some(Topic::Spill))),
        "Take the trade bus" => Action::TradeBus(sim.spare_bus()),
        "Call Control: the relief is late" => Action::Send(Message::RequestToTalk(None)),
        _ => return None,
    })
}
