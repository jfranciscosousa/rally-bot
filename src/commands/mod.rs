pub mod event;
pub mod events;
pub mod settings;

/// The values are minutes. Zero represents an explicit "none" choice.
#[derive(Clone, Copy, Debug, poise::ChoiceParameter)]
pub enum ReminderChoice {
    #[name = "15m"]
    Minutes15 = 15,
    #[name = "30m"]
    Minutes30 = 30,
    #[name = "1h"]
    Hour1 = 60,
    #[name = "2h"]
    Hours2 = 120,
    #[name = "1d"]
    Day1 = 1440,
    #[name = "none"]
    None = 0,
}
