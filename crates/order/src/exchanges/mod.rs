//! Every exchange the core trades on: one folder each, that says only how it
//! words things. Adding one is a folder beside the others and a line here.

use crate::hub::Exchange;

mod bitget;
mod bybit;
mod gate;

pub fn exchange(id: &str) -> Option<Box<dyn Exchange>> {
    Some(match id {
        "bitget" => Box::new(bitget::Bitget),
        "bybit" => Box::new(bybit::Bybit),
        "gate" => Box::new(gate::Gate::default()),
        _ => return None,
    })
}
