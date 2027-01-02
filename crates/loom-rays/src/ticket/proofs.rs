use super::Ticket;

#[kani::proof]
#[kani::unwind(3)]
fn a_ticket_is_waited_for_done_or_dropped_and_never_two_of_them() {
    let (ticket, tell) = Ticket::new();
    let [told, lost] = [kani::any(), kani::any()];
    let held = if told {
        tell();
        None
    } else {
        Some(tell).filter(|_| !lost)
    };
    assert!(ticket.waits() == held.is_some());
    assert!(ticket.done() == told);
    assert!(ticket.dropped() == (lost && !told));
}
