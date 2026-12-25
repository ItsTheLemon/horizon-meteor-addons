//! `TimerList`.
use meteor_client::utils::millis;

#[derive(Clone, Copy, Debug)]
pub struct Timer<T> {
    pub value: T,
    pub end: i64,
    pub time: f64,
}

#[derive(Clone, Debug)]
pub struct TimerList<T>(Vec<Timer<T>>);

impl<T> Default for TimerList<T> {
    fn default() -> Self {
        TimerList(Vec::new())
    }
}

impl<T: PartialEq + Clone> TimerList<T> {
    pub fn add(&mut self, value: T, time: f64) {
        self.0.push(Timer { value, end: millis() + (time * 1000.0).round() as i64, time });
    }
    pub fn update(&mut self) {
        let now = millis();
        self.0.retain(|t| now <= t.end);
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn iter(&self) -> impl Iterator<Item = &Timer<T>> {
        self.0.iter()
    }
    pub fn values(&self) -> Vec<T> {
        self.0.iter().map(|t| t.value.clone()).collect()
    }
    /// The first that `good` says yes to, taken out.
    pub fn remove(&mut self, good: impl Fn(&Timer<T>) -> bool) -> Option<T> {
        let i = self.0.iter().position(good)?;
        Some(self.0.remove(i).value)
    }
    pub fn contains(&self, value: &T) -> bool {
        self.0.iter().any(|t| t.value == *value)
    }
}
