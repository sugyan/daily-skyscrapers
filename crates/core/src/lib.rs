//! Pure logic shared by the Worker and daily-gen: session cookies, the site's
//! day boundary, play validation and streaks.
//!
//! Nothing here reads the clock or a random source. Callers pass in the
//! current time (epoch milliseconds) and random bytes, so the whole crate can
//! be tested natively.
