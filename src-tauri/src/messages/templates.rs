//! The daily message templates (SPEC §11). Each has the parts of the day it
//! fits, a condition on your stats, and text with `{placeholders}`:
//!
//! - `{total}`: today's screen time so far (every template may use it)
//! - `{app}`, `{dur}`: an app and its time (TodayTop, YesterdayTop, Record, LateStreak)
//! - `{cat_dur}`, `{category}`: a category's time and word (Record)
//! - `{n}`, `{nth}`, `{Nth}`: nights in a row (LateStreak)
//! - `{pct}`: percent change (WeekDown, WeekUp)
//! - `{name}`: what a limit is on (LimitMissed)
//!
//! A test checks every template only uses placeholders its condition fills.
//! Keep texts under ~120 characters so they fit the medium widget.

use super::{AFTERNOON, ANY, DAYTIME, EVENING, MORNING, NIGHT, Need, Template};
use chrono::Weekday::{Fri, Mon, Sat, Sun};

const fn t(id: &'static str, slots: u8, need: Need, text: &'static str) -> Template {
    Template {
        id,
        slots,
        need,
        text,
    }
}

const GAMES: Option<&str> = Some("Games");
const CODING: Option<&str> = Some("Coding");
const SOCIAL: Option<&str> = Some("Social");
const BROWSING: Option<&str> = Some("Browsing");
const FUN: Option<&str> = Some("Entertainment");
const WORK: Option<&str> = Some("Productivity");
const OTHER: Option<&str> = Some("Other");

use Need::*;

pub const TEMPLATES: &[Template] = &[
    // Fallbacks: no claims about your stats beyond today's total.
    t(
        "m_hello_1",
        MORNING,
        Nothing,
        "Fresh day, clean slate. Let's see where it goes.",
    ),
    t(
        "m_hello_2",
        MORNING,
        Nothing,
        "Morning! Coffee first, screens second.",
    ),
    t(
        "m_hello_3",
        MORNING,
        Nothing,
        "Rise and shine. Today's story hasn't been written yet.",
    ),
    t(
        "m_hello_4",
        MORNING,
        Nothing,
        "Good things take time. So does a good morning.",
    ),
    t(
        "a_hello_1",
        AFTERNOON,
        Nothing,
        "Afternoon check-in: {total} on the clock so far.",
    ),
    t(
        "a_hello_2",
        AFTERNOON,
        Nothing,
        "Halfway through the day. Remember to blink!",
    ),
    t(
        "a_hello_3",
        AFTERNOON,
        Nothing,
        "Quick stretch? Your shoulders will thank you.",
    ),
    t(
        "a_hello_4",
        AFTERNOON,
        Nothing,
        "Snack break? You've earned it.",
    ),
    t(
        "e_hello_1",
        EVENING,
        Nothing,
        "Evening! Today's tally so far: {total}.",
    ),
    t(
        "e_hello_2",
        EVENING,
        Nothing,
        "Winding down? Today adds up to {total} so far.",
    ),
    t(
        "e_hello_3",
        EVENING,
        Nothing,
        "The day's nearly wrapped: {total} of screen time.",
    ),
    t(
        "e_hello_4",
        EVENING,
        Nothing,
        "Golden hour. Maybe look out a window for a minute?",
    ),
    t(
        "n_hello_1",
        NIGHT,
        Nothing,
        "Still up? {total} on the clock today.",
    ),
    t(
        "n_hello_2",
        NIGHT,
        Nothing,
        "Night owl mode. One more thing, then bed?",
    ),
    t(
        "n_hello_3",
        NIGHT,
        Nothing,
        "The screen will still be here tomorrow. Sleep well.",
    ),
    t(
        "n_hello_4",
        NIGHT,
        Nothing,
        "Dimming the lights helps you wind down. Just saying.",
    ),
    t(
        "any_20",
        ANY,
        Nothing,
        "Tip: every 20 minutes, look 20 feet away for 20 seconds.",
    ),
    t(
        "any_water",
        DAYTIME,
        Nothing,
        "Hydration check! When did you last have some water?",
    ),
    t(
        "any_posture",
        DAYTIME,
        Nothing,
        "Posture check: shoulders down, back straight. Better.",
    ),
    // How today is going.
    t(
        "quiet_1",
        MORNING,
        QuietSoFar,
        "Nothing much tracked yet today. A gentle start.",
    ),
    t(
        "quiet_2",
        AFTERNOON,
        QuietSoFar,
        "Barely any screen time today. Enjoying the offline life?",
    ),
    t(
        "quiet_3",
        MORNING | AFTERNOON,
        QuietSoFar,
        "Quiet day on the screen so far. Love that for you.",
    ),
    t(
        "light_1",
        AFTERNOON | EVENING | NIGHT,
        LightDay,
        "Light day so far: {total} total. Nice.",
    ),
    t(
        "light_2",
        AFTERNOON | EVENING,
        LightDay,
        "Only {total} of screen time today. Breezy.",
    ),
    t(
        "light_3",
        EVENING | NIGHT,
        LightDay,
        "A light {total} today. Your eyes say thanks.",
    ),
    t(
        "heavy_1",
        AFTERNOON | EVENING,
        HeavyDay,
        "Big screen day: {total} already. Maybe a walk?",
    ),
    t(
        "heavy_2",
        AFTERNOON | EVENING | NIGHT,
        HeavyDay,
        "{total} today. Time for a proper break?",
    ),
    t(
        "heavy_3",
        EVENING | NIGHT,
        HeavyDay,
        "That's {total} on screens today. Rest those eyes tonight.",
    ),
    t(
        "below_1",
        EVENING | NIGHT,
        BelowAverage,
        "Today is well under your usual: {total} so far. Calm day.",
    ),
    t(
        "below_2",
        EVENING | NIGHT,
        BelowAverage,
        "Lighter than your average day: {total}. Nicely done.",
    ),
    t(
        "above_1",
        EVENING | NIGHT,
        AboveAverage,
        "Busier than usual today: {total} on screens.",
    ),
    t(
        "above_2",
        EVENING | NIGHT,
        AboveAverage,
        "{total} today, more than your usual. Unplug for a bit?",
    ),
    // Today's top app, by category.
    t(
        "tt_any_1",
        AFTERNOON | EVENING,
        TodayTop(None),
        "So far today, {app} leads with {dur}.",
    ),
    t(
        "tt_any_2",
        AFTERNOON | EVENING,
        TodayTop(None),
        "{app} is today's favorite: {dur} and counting.",
    ),
    t(
        "tt_games_1",
        AFTERNOON | EVENING,
        TodayTop(GAMES),
        "{app} is leading today with {dur}. GG so far.",
    ),
    t(
        "tt_games_2",
        AFTERNOON | EVENING | NIGHT,
        TodayTop(GAMES),
        "{dur} of {app} today. Save your progress, and your posture.",
    ),
    t(
        "tt_games_3",
        AFTERNOON | EVENING,
        TodayTop(GAMES),
        "Today's main quest: {app}, {dur} and counting.",
    ),
    t(
        "tt_code_1",
        AFTERNOON | EVENING,
        TodayTop(CODING),
        "{dur} in {app} today. Hope the build is green.",
    ),
    t(
        "tt_code_2",
        AFTERNOON | EVENING,
        TodayTop(CODING),
        "Deep in {app}: {dur} today. Don't forget to commit.",
    ),
    t(
        "tt_code_3",
        AFTERNOON | EVENING | NIGHT,
        TodayTop(CODING),
        "{app} has had {dur} of you today. May your bugs be shallow.",
    ),
    t(
        "tt_social_1",
        AFTERNOON | EVENING,
        TodayTop(SOCIAL),
        "{dur} on {app} today. Catching up with everyone?",
    ),
    t(
        "tt_social_2",
        AFTERNOON | EVENING,
        TodayTop(SOCIAL),
        "{app} is today's hangout spot: {dur} so far.",
    ),
    t(
        "tt_browse_1",
        AFTERNOON | EVENING,
        TodayTop(BROWSING),
        "{dur} in {app} today. How many tabs is it now?",
    ),
    t(
        "tt_browse_2",
        AFTERNOON | EVENING,
        TodayTop(BROWSING),
        "Today's top app: {app} with {dur}. The internet is big.",
    ),
    t(
        "tt_fun_1",
        AFTERNOON | EVENING | NIGHT,
        TodayTop(FUN),
        "{dur} of {app} today. Good episode?",
    ),
    t(
        "tt_fun_2",
        AFTERNOON | EVENING,
        TodayTop(FUN),
        "{app} is winning today with {dur}. Popcorn optional.",
    ),
    t(
        "tt_work_1",
        AFTERNOON | EVENING,
        TodayTop(WORK),
        "{dur} in {app} today. Getting things done.",
    ),
    t(
        "tt_work_2",
        AFTERNOON | EVENING,
        TodayTop(WORK),
        "{app} leads today with {dur}. Productive vibes.",
    ),
    t(
        "tt_other_1",
        AFTERNOON | EVENING,
        TodayTop(OTHER),
        "{app} is today's top app, at {dur}.",
    ),
    // Yesterday's top app, by category.
    t(
        "yt_any_1",
        MORNING,
        YesterdayTop(None),
        "Morning! Yesterday's top app was {app}, with {dur}.",
    ),
    t(
        "yt_any_2",
        MORNING,
        YesterdayTop(None),
        "Quick recap: yesterday was mostly {app} ({dur}).",
    ),
    t(
        "yt_games_1",
        MORNING,
        YesterdayTop(GAMES),
        "Morning! Yesterday you spent {dur} in {app}. Any good loot?",
    ),
    t(
        "yt_games_2",
        MORNING,
        YesterdayTop(GAMES),
        "Yesterday's high score: {dur} of {app}.",
    ),
    t(
        "yt_games_3",
        MORNING | AFTERNOON,
        YesterdayTop(GAMES),
        "{app} got {dur} of your time yesterday. Worth it?",
    ),
    t(
        "yt_code_1",
        MORNING,
        YesterdayTop(CODING),
        "Morning! Yesterday you spent {dur} in {app}. Productive!",
    ),
    t(
        "yt_code_2",
        MORNING,
        YesterdayTop(CODING),
        "{dur} of {app} yesterday. Hope the code still works this morning.",
    ),
    t(
        "yt_code_3",
        MORNING | AFTERNOON,
        YesterdayTop(CODING),
        "Yesterday: {dur} in {app}. Ship anything fun?",
    ),
    t(
        "yt_social_1",
        MORNING,
        YesterdayTop(SOCIAL),
        "Yesterday you spent {dur} on {app}. Lots to catch up on?",
    ),
    t(
        "yt_social_2",
        MORNING | AFTERNOON,
        YesterdayTop(SOCIAL),
        "{app} had {dur} of your yesterday. Hope the chats were good.",
    ),
    t(
        "yt_browse_1",
        MORNING,
        YesterdayTop(BROWSING),
        "Yesterday's top app: {app}, with {dur} of browsing.",
    ),
    t(
        "yt_browse_2",
        MORNING | AFTERNOON,
        YesterdayTop(BROWSING),
        "{dur} in {app} yesterday. Find anything good down the rabbit hole?",
    ),
    t(
        "yt_fun_1",
        MORNING,
        YesterdayTop(FUN),
        "Yesterday: {dur} of {app}. Anything worth recommending?",
    ),
    t(
        "yt_fun_2",
        MORNING | AFTERNOON,
        YesterdayTop(FUN),
        "{app} kept you company for {dur} yesterday.",
    ),
    t(
        "yt_work_1",
        MORNING,
        YesterdayTop(WORK),
        "Morning! Yesterday you put {dur} into {app}. Solid work.",
    ),
    t(
        "yt_work_2",
        MORNING | AFTERNOON,
        YesterdayTop(WORK),
        "{dur} in {app} yesterday. Today's to-do list awaits.",
    ),
    t(
        "yt_other_1",
        MORNING,
        YesterdayTop(OTHER),
        "Yesterday's most used app was {app}, at {dur}.",
    ),
    // Yesterday was a category's biggest day of the week.
    t(
        "rec_any",
        MORNING | AFTERNOON,
        Record(None),
        "Yesterday was your biggest {category} day this week: {cat_dur}.",
    ),
    t(
        "rec_games",
        MORNING | AFTERNOON,
        Record(GAMES),
        "Yesterday you spent {dur} in {app}. That's your longest gaming day this week.",
    ),
    t(
        "rec_code",
        MORNING | AFTERNOON,
        Record(CODING),
        "Morning! Yesterday you spent {dur} in {app}. That's your longest coding day this week.",
    ),
    t(
        "rec_social",
        MORNING | AFTERNOON,
        Record(SOCIAL),
        "{cat_dur} of social apps yesterday, your most this week. Popular!",
    ),
    t(
        "rec_browse",
        MORNING | AFTERNOON,
        Record(BROWSING),
        "Yesterday was your biggest browsing day this week: {cat_dur}, mostly {app}.",
    ),
    t(
        "rec_fun",
        MORNING | AFTERNOON,
        Record(FUN),
        "{cat_dur} of entertainment yesterday, a high for the week. Binge confirmed.",
    ),
    t(
        "rec_work",
        MORNING | AFTERNOON,
        Record(WORK),
        "Your most productive-app day this week was yesterday: {cat_dur}. Nice work.",
    ),
    // The same app late at night, several nights in a row.
    t(
        "late_any_n1",
        NIGHT,
        LateStreak(None),
        "Late-night {app} again? {Nth} night in a row.",
    ),
    t(
        "late_any_n2",
        NIGHT,
        LateStreak(None),
        "{Nth} night in a row with {app} past 10 PM. The pillow misses you.",
    ),
    t(
        "late_any_m",
        MORNING,
        LateStreak(None),
        "That was the {nth} late night of {app} in a row. Early one tonight?",
    ),
    t(
        "late_games_n1",
        NIGHT,
        LateStreak(GAMES),
        "{app} after dark, {nth} night running. One more run, then sleep?",
    ),
    t(
        "late_games_n2",
        NIGHT,
        LateStreak(GAMES),
        "Late-night {app} again? {Nth} night in a row.",
    ),
    t(
        "late_games_m",
        MORNING,
        LateStreak(GAMES),
        "{Nth} late night of {app} in a row. Sleep is a power-up too.",
    ),
    t(
        "late_code_n",
        NIGHT,
        LateStreak(CODING),
        "Late-night {app} session number {n}. The bugs can wait till morning.",
    ),
    t(
        "late_social_n",
        NIGHT,
        LateStreak(SOCIAL),
        "{app} at this hour again? {Nth} night in a row.",
    ),
    t(
        "late_fun_n",
        NIGHT,
        LateStreak(FUN),
        "{Nth} late night of {app} in a row. Just one more episode, right?",
    ),
    t(
        "late_browse_n",
        NIGHT,
        LateStreak(BROWSING),
        "Scrolling {app} late again, {nth} night running. The internet never sleeps; you should.",
    ),
    // This week against last week.
    t(
        "week_down_1",
        AFTERNOON | EVENING,
        WeekDown,
        "Down {pct}% from last week so far. Nice trend.",
    ),
    t(
        "week_down_2",
        AFTERNOON | EVENING,
        WeekDown,
        "This week is running {pct}% lighter than last week.",
    ),
    t(
        "week_down_3",
        MORNING,
        WeekDown,
        "Good news: you're {pct}% under last week's pace.",
    ),
    t(
        "week_up_1",
        AFTERNOON | EVENING,
        WeekUp,
        "This week is running {pct}% heavier than last week.",
    ),
    t(
        "week_up_2",
        MORNING | AFTERNOON,
        WeekUp,
        "Up {pct}% on last week so far. Something good on?",
    ),
    // Limits.
    t(
        "limits_kept_1",
        MORNING | AFTERNOON,
        LimitsKept,
        "You stayed under all your limits yesterday. High five!",
    ),
    t(
        "limits_kept_2",
        MORNING,
        LimitsKept,
        "Yesterday: every limit kept. That's discipline.",
    ),
    t(
        "limit_missed_1",
        MORNING,
        LimitMissed,
        "Yesterday's {name} limit ran out. Fresh budget today!",
    ),
    t(
        "limit_missed_2",
        MORNING | AFTERNOON,
        LimitMissed,
        "You went past the {name} limit yesterday. Today's a new day.",
    ),
    // New here.
    t(
        "new_1",
        ANY,
        NewHere,
        "Welcome to ScreenGlance! Stats get more interesting after a day or two.",
    ),
    t(
        "new_2",
        ANY,
        NewHere,
        "Hi there! Still getting to know your days. Check back tomorrow for a recap.",
    ),
    // Days of the week.
    t(
        "mon_1",
        MORNING,
        Weekday(Mon),
        "Monday again. Ease into it.",
    ),
    t(
        "mon_2",
        MORNING | AFTERNOON,
        Weekday(Mon),
        "New week, new numbers. Let's go.",
    ),
    t(
        "fri_1",
        AFTERNOON | EVENING,
        Weekday(Fri),
        "It's Friday! The weekend is almost here.",
    ),
    t(
        "sat_1",
        DAYTIME,
        Weekday(Sat),
        "Saturday! Hope there's some offline fun planned.",
    ),
    t(
        "sun_1",
        MORNING | AFTERNOON,
        Weekday(Sun),
        "Sunday reset: a good day for a walk.",
    ),
    t(
        "sun_2",
        EVENING,
        Weekday(Sun),
        "Sunday evening. Get some rest before the week starts.",
    ),
];
