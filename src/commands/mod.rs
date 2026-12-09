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

#[allow(dead_code)] // S5 and S6 remove this allowance when they use it.
impl ReminderChoice {
    /// Reminder minutes for storage. The "none" choice is None.
    pub fn minutes(self) -> Option<i32> {
        match self {
            Self::None => None,
            other => Some(other as i32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ReminderChoice;

    #[test]
    fn reminder_choice_minutes() {
        assert_eq!(ReminderChoice::Hour1.minutes(), Some(60));
        assert_eq!(ReminderChoice::None.minutes(), None);
    }
}
