//! Herbert's lines, in one place. The English line is the key of the six-language catalogs (locales/), so every
//! line here is, byte for byte, the one in herbert-texts.js. Plain words, short: the speech bubble is 200 px wide.
//! 2.0.0 adds the lines for his surroundings (nature.rs): seven reactions, and the groups `occasions`, `blooms` and
//! `sky` at the end, and what he tells about a thing that is clicked (`tell`). Those have no counterpart in
//! herbert-texts.js.
//!
//! Every key may hold one line or a list; from a list he takes each line once, in random order, before any repeats.
//! "{name}" is the person's name when the app knows it (the user name in his settings); ", {name}" disappears when it
//! does not.
//!
//! Upstream: src/renderer/herbert/herbert-texts.js (HERBERT_TEXTS).

/// What a key holds: one line, a list of lines, or more keys.
#[derive(Debug)]
pub enum Entry {
    One(&'static str),
    Many(&'static [&'static str]),
    Group(&'static [(&'static str, Entry)]),
}

use Entry::{Group, Many, One};

pub static TEXTS: &[(&str, Entry)] = &[
    // Said once when the window opens, by the hour of the day.
    ("greetingMorning", Many(&[
        "Good morning, {name}! Herbert reporting for duty.",
        "Morning! The rainbow bridge is open and I’m on it.",
        "Good morning! Coffee first, calendars second. I’ll handle the second.",
        "Rise and shine! Your calendars slept well.",
        "Morning, {name}. I’ve already checked the mail twice.",
        "A fresh day, a fresh page. Good morning!",
        "Good morning! The early unicorn gets the mail.",
        "Morning! Shall we make today a good one?",
        "Good morning! I kept watch all night. Nothing escaped.",
        "Up and at it! Good morning, {name}.",
        "Good morning! Stretch, breathe, go. I’ve got the rest.",
    ])),
    ("greetingAfternoon", Many(&[
        "Good afternoon, {name}! Your calendars are in good hooves.",
        "Afternoon! Half the day done, and done well.",
        "Good afternoon! The mail is flowing, the bridge is holding.",
        "Afternoon, {name}. Have you had lunch? Just asking.",
        "Good afternoon! Still here, still delivering.",
        "Afternoon! A good time for a small win.",
        "Good afternoon! Nothing slipped past me so far.",
        "Afternoon, {name}! Steady as a unicorn goes.",
        "Good afternoon! The sun’s on the bridge today.",
        "Afternoon! Let’s keep the good part of the day going.",
        "Good afternoon! All deliveries on time.",
    ])),
    ("greetingEvening", Many(&[
        "Good evening, {name}! Still delivering, same as always.",
        "Evening! Nice work today, whatever it was.",
        "Good evening! The bridge is lit, the mail is sorted.",
        "Evening, {name}. Time to slow down a little?",
        "Good evening! I’ll keep an eye on things tonight.",
        "Evening! The day is winding down. You can too.",
        "Good evening! One more look at tomorrow, then rest.",
        "Evening, {name}! You made it through. Well done.",
        "Good evening! Quiet on the bridge. Just how I like it.",
        "Evening! Put your hooves up, I’m on duty.",
        "Good evening! Tomorrow is already sorted on my side.",
    ])),
    ("greetingNight", Many(&[
        "Up late, {name}? I’ll keep watch. Rest when you can.",
        "Night shift! I don’t mind. You should sleep, though.",
        "Still awake? The calendars are fine. You could rest.",
        "Late night, {name}. Be gentle with yourself.",
        "Good night! Or good very-late evening. I’m here either way.",
        "The bridge is quiet at night. Peaceful, isn’t it?",
        "Night owl? Me too. But only one of us needs sleep.",
        "It’s late, {name}. Nothing here that can’t wait till morning.",
        "Working late? I’ll hold the fort. Go easy.",
        "Good night! Stars over the rainbow bridge tonight.",
        "The world’s asleep. I’m not. Whatever you need.",
    ])),

    // The first greeting of the day adds the weekday.
    ("weekday", Group(&[
        ("0", One("Happy Sunday, {name}. Rest counts as progress.")),
        ("1", One("Happy Monday! Fresh week, fresh hooves.")),
        ("2", One("Happy Tuesday! A good day for quiet progress.")),
        ("3", One("Happy Wednesday! Halfway there, {name}.")),
        ("4", One("Happy Thursday! Almost the weekend.")),
        ("5", One("Happy Friday, {name}! You made it.")),
        ("6", One("Happy Saturday! The bridge runs, you don’t have to.")),
    ])),

    // Everything is fine.
    ("content", Many(&[
        "All is well. Everything is in sync.",
        "All clear! Every calendar matches Proton.",
        "In sync, {name}. Nothing to worry about.",
        "All good here. The mail is where it should be.",
        "Everything is in order. I checked twice.",
        "All quiet and all correct.",
        "Synced, sorted, smiling.",
        "Everything’s where it belongs. Nice.",
        "All is well on the bridge.",
        "In sync. You can forget about me for a while.",
        "Perfect sync. Not a crumb out of place.",
    ])),

    // A sync failed.
    ("worried", Many(&[
        "Oh no, a sync went wrong. Please have a look at the app.",
        "Something didn’t go through. The app knows more.",
        "Hmm, a sync failed. Could you check the app?",
        "A delivery got stuck. Please look at the app.",
        "Trouble on the bridge. The app has the details.",
        "Something went wrong with a sync. I’m sorry.",
        "I couldn’t finish a sync. Please check the app.",
        "A sync error, {name}. Have a look when you can.",
        "Not all mail arrived. The app will tell you why.",
        "Something’s off with a sync. Please take a look.",
        "A sync didn’t work. I’ll keep trying; the app has the details.",
    ])),


    // A sample line for the demo's "Talking" button.
    ("talkingSample", One("Express delivery, straight across the rainbow bridge!")),

    // Now and then, never more than one at a time, never while he worries.
    ("encouragements", Many(&[
        "Just so you know: you’re amazing.",
        "Whatever today brings, you’ve got this.",
        "A small reminder that you’re doing great.",
        "You’re doing better than you think.",
        "Take a breath. You’re wonderful.",
        "You showed up today. That already counts.",
        "Somebody is glad you exist. I’m one of them.",
        "You handle more than most people ever see.",
        "Your calendar is full because people want you there.",
        "Not everything is urgent. You’re allowed to breathe.",
        "You’ve made it through every hard day so far. Full score.",
        "The way you keep going is quietly heroic.",
        "You don’t need to be perfect to be wonderful.",
        "A unicorn believes in you. That’s official.",
        "Whatever you’re working on is lucky to have you.",
        "Kindness like yours is rarer than unicorns.",
        "Rest is part of the work. You’ve earned some.",
        "You notice things other people miss. That’s a gift.",
        "If today is heavy, tomorrow gets a fresh page.",
        "Someone remembers something nice you did. Promise.",
        "You make this little bridge worth running.",
        "Your best is enough. It always was.",
        "Even unicorns have off days. You’re still amazing.",
        "You’re not behind. You’re exactly where the day is.",
        "Proud of you. No reason needed.",
    ])),


    // Reactions to things that happen while the bridge runs (herbert.react(name)).
    ("reactions", Group(&[
        ("delivered", Many(&[
            "Delivered! Your change is in Proton.",
            "Done! Proton has it.",
            "Express delivery, complete.",
            "That one’s through. Next!",
            "Saved to Proton. Smooth as silk.",
            "Delivered across the rainbow bridge.",
            "Proton says thanks. Well, I do.",
            "In the bag and out again. Delivered.",
            "Change delivered, no detours.",
            "Proton has your change. All good.",
            "One more delivery for the books.",
        ])),
        // 1.0.6: every finished sync (the adapter sees the last successful sync move on).
        ("synced", Many(&[
            "Sync done. Your calendars are up to date.",
            "All synced! Proton and your app agree.",
            "Fresh from Proton. Everything matches.",
            "Synced. Nothing missing, nothing extra.",
            "Another round done. All calendars current.",
            "Checked with Proton: all in order.",
            "Sync complete. The bridge holds.",
            "Up to date, {name}. Carry on.",
            "Done syncing. Not a single event left behind.",
            "Proton and I had a word. All agreed.",
            "Synced across the rainbow. Smooth run.",
        ])),
        ("incoming", Many(&[
            "New mail for your calendar.",
            "Something new came in from Proton.",
            "Fresh events, straight from Proton.",
            "Incoming! Your calendar just changed.",
            "A change from Proton. Already in your app.",
            "New in your calendar. Have a look.",
            "Mail from the other side of the bridge.",
            "Proton sent something. It’s in your calendar now.",
            "Your calendar grew a little.",
            "Something changed in Proton. Synced.",
            "New delivery for you, from Proton.",
        ])),
        ("invitation", Many(&[
            "You’ve been invited somewhere!",
            "An invitation! Someone wants you there.",
            "Mail with a bow on it: an invitation.",
            "You’re wanted at a meeting. Lucky them.",
            "An invitation arrived. Accept, maybe, or decline, your call.",
            "Somebody planned something with you in it.",
            "New invitation. No pressure, I just deliver.",
            "Invitation delivered. The organizer is waiting.",
            "You’ve got an invite!",
            "An invitation! Shall I fetch a tie? No? Fine.",
            "Special delivery: an invitation.",
        ])),
        ("answered", Many(&[
            "Your answer is on its way to the organizer.",
            "Answer sent. They’ll know in a moment.",
            "Reply delivered, across the bridge.",
            "Told the organizer. Done.",
            "Your answer went out. Nicely done.",
            "Reply on its way, express.",
            "The organizer has your answer.",
            "Answered! That’s one less thing.",
            "Your reply is out. Sealed and sent.",
            "Sent your answer. Hooves crossed it suits them.",
            "Reply delivered. Good manners, {name}.",
        ])),
        ("cancelled", Many(&[
            "That meeting is off. More time for you.",
            "Cancelled. Your calendar just got lighter.",
            "A meeting went away. Enjoy the gap.",
            "Cancelled! Free time appeared.",
            "That one’s off. Do something nice with the hour.",
            "A cancellation. Some days bring gifts.",
            "Meeting cancelled. I took it out for you.",
            "One meeting fewer. Breathe.",
            "Cancelled. I’ll tidy the calendar.",
            "That meeting is gone. No tears here.",
            "A cancellation came in. All tidied up.",
        ])),
        ("refused", Many(&[
            "Proton can’t do that one. Sorry!",
            "That’s not something Proton allows. I tried.",
            "Proton said no to that edit. Sorry.",
            "Hmm, Proton won’t take that one.",
            "That change can’t go through. The app says why.",
            "Not possible in Proton, I’m afraid.",
            "Proton refused that one. Not my hooves’ fault.",
            "That one bounced off Proton. Sorry!",
            "Proton has no place for that. Have a look at the app.",
            "Couldn’t deliver that one. Proton doesn’t do it.",
            "That edit stays here; Proton won’t take it.",
        ])),
        ("slowdown", Many(&[
            "Proton says: easy now. We’ll wait a moment.",
            "Proton asked for a breather. Waiting politely.",
            "Slow down, says Proton. So I sit.",
            "A short pause; Proton needs a moment.",
            "Proton is busy. I’ll try again shortly.",
            "Waiting for Proton. Patience is a virtue.",
            "Proton wants a little quiet. Fine by me.",
            "Holding the mail for a moment. Proton’s request.",
            "Short break, Proton’s orders.",
            "Proton asked me to wait. Humming meanwhile.",
            "Proton’s a bit swamped. Back soon.",
        ])),
        ("offline", Many(&[
            "No internet right now. I’ll wait here until it’s back.",
            "I can’t reach Proton: the connection is gone. Nothing is lost.",
            "We’re offline. Your changes wait with me until the internet is back.",
            "No connection. I’ll keep watch… and maybe nap a little.",
        ])),
        ("retrying", Many(&[
            "Trying to get back in sync. I’ll tell you when it worked.",
            "One more try. Not sure yet.",
            "I’m trying again. Hooves crossed.",
            "Reaching for Proton again. Let’s see.",
        ])),
        ("online", Many(&[
            "Back online! Catching up now.",
            "The bridge is open again! Fetching the mail.",
            "Connection’s back. On it.",
            "We’re online! Let me see what I missed.",
            "Reconnected. Nothing was lost.",
            "Internet’s back. So am I.",
            "Online again! Catching up, hooves flying.",
            "Back on the bridge. Sorting the backlog.",
            "Connected! Delivering what piled up.",
            "There you are, internet. Missed you.",
            "Back online, {name}. All caught up soon.",
        ])),
        ("wake", Many(&[
            "Mmh… good to see you again.",
            "Oh! Hello. Just a quick nap.",
            "Yawn… right, checking the mail.",
            "Morning? Evening? Doesn’t matter, I’m up.",
            "Mmh… the Mac woke me. Let’s see what’s new.",
            "Stretch… and back to work.",
            "I was dreaming of rainbows. Anyway, hello!",
            "Awake! Mostly. Checking the calendars.",
            "Good to be back. Let me catch up.",
            "Mmh… did I miss anything? Looking.",
            "Up again! Hooves on the bridge.",
        ])),
        ("signedIn", Many(&[
            "Welcome aboard!",
            "Signed in! Let the deliveries begin.",
            "Hello, new account! Fetching your calendars.",
            "Welcome! I’ll take good care of these.",
            "Signed in. The bridge just got busier. Lovely.",
            "All set! Your calendars are on their way.",
            "Welcome aboard the rainbow bridge!",
            "Signed in. I’ve already started.",
            "A new account! I love a new account.",
            "Welcome, {name}! Hooves at the ready.",
            "Signed in and syncing. Nice to meet you.",
        ])),
        ("signInNeeded", Many(&[
            "Proton would like you to sign in again.",
            "Proton needs a fresh sign-in. The app shows where.",
            "Could you sign in again? Proton asked.",
            "Sign-in needed. Nothing is lost, I promise.",
            "Proton forgot who we are. A sign-in will fix it.",
            "A quick sign-in, please. Then I carry on.",
            "The session ended. The app has a Sign in button.",
            "Proton wants to see you. Sign in when you can.",
            "I need you for a moment: sign in again, please.",
            "Sign-in required. I’ll wait right here.",
            "Proton asks for a sign-in. Mail waits meanwhile.",
        ])),
        ("appConnected", Many(&[
            "Your calendar app found me. Hello!",
            "A calendar app connected. We’re in business.",
            "Hello, calendar app! Mail is ready.",
            "Your app is talking to me. Excellent.",
            "Calendar app connected. Deliveries can begin.",
            "There’s your app! Handing over the calendars.",
            "Connected to your calendar app. Hooves up!",
            "Your app and I are now friends.",
            "First request from your app. Lovely.",
            "Calendar app online. Serving the mail.",
            "Your app checked in. All is flowing.",
        ])),
        ("appMissing", Many(&[
            "Is your calendar app still around? I’m right here.",
            "Haven’t heard from your calendar app in a while.",
            "Your app went quiet. Is it still open?",
            "No calendar app has asked lately. Just saying.",
            "Hello? Calendar app? I have mail for you.",
            "It’s quiet. Is your calendar app running?",
            "Your app hasn’t called. I’m keeping the mail warm.",
            "No requests in a while. Maybe check your app?",
            "Waiting for your calendar app. No rush.",
            "Your calendar app seems to be away. I’m not.",
            "The app hasn’t asked for a while. All kept safe here.",
        ])),
        ("updateAvailable", Many(&[
            "There’s a new version waiting. Fancy!",
            "An update! New hooves, maybe.",
            "New version available. Shiny.",
            "The app can update. Ooh.",
            "A new version came in. Want to try it?",
            "Update ready. I hear it’s good.",
            "Something new to install. Exciting!",
            "The bridge has a new version. Same unicorn.",
            "An update is waiting whenever you like.",
            "New version! Fresh paint on the bridge.",
            "Update available. I’m curious too.",
        ])),
        ("refresh", Many(&[
            "Full check-up, every corner of every calendar.",
            "Reading everything again. Thorough mode.",
            "Full refresh! Sweeping the whole bridge.",
            "Checking every calendar from the top.",
            "A complete look at all your calendars.",
            "Refreshing it all. Hooves rolled up.",
            "Everything, again, carefully.",
            "Full listing in progress. Back in a moment.",
            "Reading all the mail again, just to be sure.",
            "Top to bottom check. Nothing escapes.",
            "Refresh! Every event gets a second look.",
        ])),
        ("quiet", Many(&[
            "All quiet. I’m humming to myself.",
            "Nothing new for hours. Peaceful.",
            "Quiet day. I counted the clouds.",
            "Not a change in sight. I don’t mind.",
            "All calm on the bridge.",
            "Nothing’s happening. That’s allowed.",
            "A quiet stretch. Humming a little tune.",
            "Still here, still quiet, still happy.",
            "No mail for a while. Enjoying the view.",
            "It’s calm. Good moment for a breath.",
            "Quiet hours. Even unicorns like those.",
        ])),
        ("busyDay", Many(&[
            "Busy day ahead. I’ve got your back.",
            "A full day today. One thing at a time.",
            "Lots on today. You’ll manage, {name}.",
            "Busy calendar. Deep breath, then go.",
            "A packed day. I’ll keep it all in order.",
            "Full day ahead. Don’t forget to eat.",
            "Big day! I’ll keep the mail moving.",
            "Lots of meetings. Lots of you to go round.",
            "Busy one today. Pace yourself.",
            "A crowded calendar. I believe in you.",
            "Many events today. I’ll keep them tidy.",
        ])),
        ("freeDay", Many(&[
            "Nothing on today. Enjoy it!",
            "A free day! Do something nice.",
            "Empty calendar. What a gift.",
            "Nothing planned today. Perfect.",
            "No meetings! The day is yours.",
            "A clear day. Rest, or play, or both.",
            "Nothing on the calendar. I approve.",
            "A free day, {name}. You earned it.",
            "Blank page today. Fill it with something good.",
            "No events today. Unicorn-approved.",
            "Nothing scheduled. Breathe it in.",
        ])),
        ("poke", Many(&[
            "Hehe, that tickles.",
            "Boop received.",
            "Yes? I’m listening.",
            "Hehe! Again?",
            "Careful, I’m ticklish.",
            "Hello to you too!",
            "That’s my spot! Hehe.",
            "Poke accepted. Hello, {name}.",
            "Hehe. You found me.",
            "Hi! Need anything?",
            "Giggle. Can’t help it.",
        ])),
        ("thanks", Many(&[
            "Thank you for keeping me in oats!",
            "You did that? Thank you, {name}!",
            "A donation! I’m blushing.",
            "Thank you! The bridge runs on kindness like yours.",
            "Oats secured. Thank you so much!",
            "You’re too kind. Thank you!",
            "Thank you! I’ll deliver extra carefully.",
            "A gift! From you! Thank you.",
            "That means a lot. Thank you, {name}.",
            "Thank you! Pro Version unlocked, heart included.",
            "My hooves are shaking. Thank you!",
        ])),

        // Poked while asleep (no connection): he mumbles something kind without waking.
        ("sleepyLove", Many(&[
            "Mmh… you’re amazing… zzz.",
            "…still proud of you… zzz.",
            "Zzz… the internet is gone, you are not… zzz.",
            "Mmh… even offline, you’re wonderful.",
            "…five more minutes… you’re great, though… zzz.",
            "Zzz… whoever is poking me is amazing… zzz.",
            "Mmh… no connection, all my affection… zzz.",
            "…dreaming of your calendar… it’s lovely… zzz.",
            "Zzz… you’ve got this… I’ve got the nap.",
            "Mmh… you matter… zzz.",
            "…I’d wake up for you… almost… zzz.",
        ])),

        // After trouble, when things are fine again.
        ("relief", Many(&[
            "Phew! All is well again.",
            "Back on track. That was a bumpy one.",
            "Sorted! Thank you for your patience.",
            "We’re good again. Deep breath.",
            "Fixed! The bridge is steady again.",
        ])),

        // Herbert's own small life while he is idle.
        ("coffee", Many(&[
            "Coffee break. Back in a moment.",
            "Mmm, coffee. Don’t mind me.",
            "A quick coffee. Rainbow roast.",
            "Coffee time! Still watching the mail, of course.",
            "One small coffee. Then onwards.",
            "Sipping. Thinking. Mostly sipping.",
            "Coffee! The bridge runs on it.",
            "Just a little cup. Want one?",
            "Mmm. That’s the good stuff.",
            "Coffee break, unicorn style.",
            "Ahh. Coffee. Carry on without me for a minute.",
        ])),
        ("snack", Many(&[
            "Snack time! Crunch.",
            "An apple a day. Crunch.",
            "Mmm, apple. Don’t mind the noise.",
            "Crunch. Fuel for the bridge.",
            "A little snack. Everyone needs one.",
            "Apple break! Crunch, crunch.",
            "Mmm. Just a bite.",
            "Crunch. Okay, back to work.",
            "A quick apple. Keeps the vet away.",
            "Snack! Want half? No? More for me.",
            "Crunch. Delicious.",
        ])),
        ("stretch", Many(&[
            "Stretch… that’s better.",
            "A little stretch. Try it, {name}.",
            "Mmh, stretch. All limber again.",
            "Stretching my hooves. Join me?",
            "Ahh. Stretch. Carry on.",
            "A stretch keeps the mail moving.",
            "Stretch break. Shoulders down, {name}.",
            "Mmh. Good stretch.",
            "Just stretching. Nothing to see.",
            "Stretch… and back.",
            "A quick stretch. Highly recommended.",
        ])),
        ("sneeze", Many(&["Achoo! Pardon me.", "Achoo! Rainbow dust.", "Ah… ah… achoo!", "Achoo! Excuse me.", "Atchoo! Oops.",
            "Achoo! Must be the glitter.", "Sniff… achoo!", "Achoo! Bless me.", "Achoo! Hay fever.", "Achoo! Sorry!", "Achoo! Still a unicorn."])),
        ("daydream", Many(&[
            "Daydreaming about rainbows…",
            "Lost in thought. Nice thoughts.",
            "Thinking about clouds.",
            "Daydreaming. It’s allowed.",
            "A quiet little dream…",
            "Mmm… rainbows…",
            "Just thinking of something nice.",
            "Head in the clouds for a moment.",
            "Dreaming with my eyes open.",
            "A small daydream. Back soon.",
            "Thinking about you, actually. Good thoughts.",
        ])),
        ("hum", One("")),
        ("letter", Many(&[
            "Just reading an old letter. Sweet one.",
            "A letter in my bag. Let me see…",
            "Reading the mail. Someone’s having a party.",
            "A letter! Oh, it’s for you. Already delivered.",
            "Found a letter in my bag. Warm words.",
            "Checking the mail. All sorted.",
            "A nice letter. People are kind.",
            "Reading. Hmm, interesting.",
            "A letter from the other side of the bridge.",
            "Just the mail. All good.",
            "Old mail. Still lovely.",
        ])),
        ("trivia", Many(&[
            "Did you know? Unicorns can’t whistle. Tried.",
            "Did you know? A rainbow has no end. I checked.",
            "Did you know? My horn is for pointing at good news.",
            "Did you know? Unicorns never lose mail. Never.",
            "Did you know? I can count to a thousand. In events.",
            "Did you know? Hooves are great for stamping letters.",
            "Did you know? Unicorns dream in colour. Seven colours.",
            "Did you know? A calendar is just a map of your time.",
            "Did you know? I was born on 28 October 2026.",
            "Did you know? A good nap fixes most things. Not syncs.",
            "Did you know? You’ve been amazing this whole time.",
        ])),
        ("welcomeBack", Many(&[
            "Oh! You’re back. Hello, {name}!",
            "There you are! Everything’s fine here.",
            "Welcome back! Nothing broke while you were away.",
            "Hello again! I kept the mail warm.",
            "You’re back! All synced meanwhile.",
            "Hi! Missed you a little.",
            "Welcome back. Quiet while you were gone.",
            "Oh hello! Good to see you.",
            "Back again! The bridge held.",
            "There you are, {name}. All good here.",
            "Welcome back! Want a summary? Everything’s fine.",
        ])),
        ("milestone", Many(&[
            "That’s {n} deliveries today!",
            "{n} deliveries! The bag is proud.",
            "Delivery number {n}. Not bad.",
            "{n} changes delivered today. Hooves of steel.",
            "{n} deliveries! Shall we celebrate?",
        ])),
        ("dance", Many(&[
            "Dance break!",
            "Rainbow boogie!",
            "Hooves up!",
            "Dancing! Join me?",
            "A little jig. Why not.",
            "Dance! Nobody’s watching. Except you.",
            "Wiggle wiggle!",
            "Boogie on the bridge!",
            "Unicorn dance. Patent pending.",
            "Dancing! Pure joy.",
            "A happy dance for you.",
        ])),
        ("pet", Many(&[
            "Mmm… that’s nice.",
            "Purr… do unicorns purr? This one does.",
            "Ahh. Right there.",
            "Mmm. You’re kind.",
            "That’s the spot.",
            "Hehe, nice.",
            "Mmm… thank you.",
            "Pets! My favourite.",
            "Ahh… lovely.",
            "Mmm. Five more minutes.",
            "That’s very good. Carry on.",
        ])),
        ("boop", Many(&["Boop!", "Hehe, my nose!", "Boop received.", "Snort! Hehe.", "My nose! Boop.", "Boop. Fair.", "Hehe, nose.", "Boop! Again!", "Nose boop. Classic.", "Hehe, that’s my snoot.", "Boop. Hello."])),
        ("earTickle", Many(&["Hee! My ear!", "Hehe, ticklish ears.", "Flick! Hehe.", "Ears are off limits! Hehe.", "Hee, that tickles.", "My ear! Hehe.", "Twitch. Hehe.", "Ear tickle! Hee.", "Hehe, careful.", "Hee! Ticklish.", "Flick flick. Hehe."])),
        ("hornTap", Many(&["Careful, that’s sharp!", "My horn! Mind the point.", "Ting! Careful.", "Not the horn! Hehe.", "Sharp end, {name}.", "Ting. Still pointy.", "Hehe, the horn tickles too.", "Mind the horn!", "Ting! Magic, probably.", "Careful with that.", "The horn is for good news only."])),
        ("bagPeek", Many(&["Mail? Let me check… all delivered.", "My bag! Nothing waiting right now.", "Peek! Just old letters.", "The bag is empty. Good sign.", "Looking… all delivered.", "My bag has {n} things waiting.", "Nothing in the bag. Everything’s through.", "Peeking in the bag… all tidy.", "The bag! Full of rainbow dust.", "Checking the bag… nope, all sent.", "Bag check: all clear."])),
        ("tailPull", Many(&["Hey! That’s my tail.", "Oi! The tail is attached.", "Hey! Careful back there.", "My tail! Hehe.", "Whoa! Tail!", "That’s my tail, {name}.", "Hey! Hands off the tail.", "Tail! Hehe, careful.", "Oi, the tail!", "Hey! That tickles, actually.", "Whoa! Not the tail."])),
        ("belly", Many(&["Hehehe! Belly!", "Hehe, ticklish!", "Haha! Stop! No, don’t.", "Hehehe!", "Belly tickles! Hehe.", "Haha, careful!", "Hehe! My tummy!", "Hahaha!", "Tickles! Hehe.", "Hehehe, enough!", "Haha! Okay okay."])),
        ("dizzy", Many(&["Whoa… spinning…", "Dizzy! Give me a second.", "Woo… the room is turning.", "Whoa, slow down!", "Dizzy unicorn. One moment.", "Woah… rainbows everywhere.", "Spinning… wait…", "Whoa! Too fast!", "Dizzy! Hehe.", "Woo… I’m fine… I think.", "Whoa. Steady now."])),
        ("shy", Many(&["Um… are you staring?", "Hehe. Hello.", "What? Something on my face?", "You’re looking. I noticed.", "Hi… hehe.", "Um. Hello there.", "Staring contest? You win.", "Hehe… stop it.", "I feel seen.", "Hello… hehe.", "Um. Yes?"])),
        ("typing", Many(&["Typing away! Nice rhythm.", "Look at you go!", "Busy hooves, I mean fingers.", "That’s a lot of typing. Good work.", "Clack clack clack. Love it.", "Writing something good, I bet.", "You type fast!", "Go, {name}, go!", "Keys flying. Impressive.", "Typing storm! I’ll stay out of the way.", "Whatever that is, it’s coming along."])),
        ("party", Many(&["PARTY! You found the secret!", "Herbert mode: maximum!", "You said my name! Party!", "Confetti for you!", "Secret unlocked. Dance!", "Woohoo! Party on the bridge!", "You know my name! Hooray!", "Party time!", "The magic word! Confetti!", "Hooves in the air!", "Celebrate!"])),
        ("lunch", Many(&["Lunch, {name}? Don’t skip it.", "Midday! Eat something nice.", "Lunch time. The mail can wait.", "Have you eaten? Just checking.", "Lunch! Even unicorns stop for lunch.", "Time for food. Go on.", "Lunch break. Highly recommended.", "Midday. Fuel up.", "Eat something, then conquer the afternoon.", "Lunch! I’ll hold the fort.", "Food o’clock."])),
        ("evening", Many(&["Nice work today. Remember to stop at some point.", "Evening. Whatever got done, got done.", "Good day’s work. Time to wind down.", "It’s evening. You can close the lid.", "Enough for today? I think so.", "Evening, {name}. Rest is productive too.", "The day is done. Nicely.", "Wind-down time. I’ll keep watch.", "You did enough today. Truly.", "Evening. Put the hooves up.", "Done for today? You’ve earned it."])),
        ("weekend", Many(&["It’s the weekend. Why is the bridge running? Fine, I’m here.", "Weekend! Go outside. I’ll stay.", "Saturday or Sunday, either way: rest.", "Weekend duty. I don’t mind. You should rest.", "It’s the weekend, {name}. Calendar can wait.", "Weekend! Even the mail is slower.", "A weekend. Do something that isn’t work.", "Weekend mode. Minimal mail, maximal rest.", "Weekend. I’ll be quiet. Enjoy it.", "Weekend! Rainbow bridge is open, you’re off duty.", "Weekend watch, reporting. You: relax."])),
        ("wish", Many(&["A shooting star! I made a wish. It’s about you.", "Did you see that? Wished for a good week for you.", "Shooting star! Wish made.", "A star fell. I wished you’d sleep well.", "Shooting star! My wish: easy syncs and easy days.", "Star! Wished for you. Shh.", "A falling star. Wish granted, probably.", "Shooting star over the bridge. Made a wish.", "Star! I wished for good mail.", "A wish on a star, for you.", "Shooting star! Quick, wish!"])),
        ("birthday", Many(&["It’s my birthday! Cake for everyone!", "Birthday unicorn! One year older, same horn.", "My birthday! Thank you for being here.", "Cake day! It’s my birthday.", "Happy birthday to me! Confetti!"])),
        ("userBirthday", Many(&["Happy birthday, {name}! Confetti for you!", "It’s your birthday! Cake, now.", "Happy birthday! Best day on the calendar.", "Your birthday! I’m so glad you were born.", "Happy birthday, {name}! Extra hearts today."])),
        // 2.0.0: what is around him (nature.rs).
        ("butterfly", Many(&[
            "A butterfly! Don’t move. Well, you can. I won’t.",
            "Oh, look at that one go.",
            "Butterflies don’t carry mail. Shame, they’d be good at it.",
            "It landed on my horn once. Best day ever.",
            "Flutter by, little one.",
            "So light. I’m a little jealous.",
        ])),
        ("queenBee", Many(&[
            "A queen bee! That’s rare. Make a wish, {name}.",
            "Your Majesty! A bumblebee queen. We’re lucky today.",
            "Look, a queen! The whole summer starts with her.",
        ])),
        ("firstSnow", Many(&[
            "It’s snowing! Everything goes quiet when it snows.",
            "Snow! I’ll catch one on my nose.",
            "The first flakes of today. Lovely.",
            "Snowflakes! No two alike, and I’ve checked a few.",
        ])),
        ("leaves", Many(&[
            "A leaf, by air mail. No stamp, though.",
            "The trees are sending letters again.",
            "Falling leaves. Autumn’s confetti.",
            "There goes another one. Autumn is busy.",
        ])),
        ("eggFound", Many(&[
            "You found one! That’s {n} so far.",
            "An egg! {n} found. They’re not well hidden, I admit.",
            "Egg number {n}! I hid them myself. Can you tell?",
            "Found it! {n} down. I’m no good at hiding.",
        ])),
        ("eggsAll", Many(&[
            "All six! You’re better at this than I am at hiding.",
            "That’s every egg. Happy Easter, {name}!",
        ])),
        ("coffeeBreak", Many(&[
            "Coffee break! A big cup today. The mail is still watched.",
            "Ten minutes, one large coffee. Join me, {name}?",
            "Break time. This cup is nearly as big as my head.",
            "Mmm. Steaming hot. Don’t worry, I can sip and watch.",
            "A proper coffee break. You should take one too.",
        ])),
        ("rain", Many(&[
            "A little shower. The flowers ordered it.",
            "It’s raining. Good thing mail is waterproof. Mostly.",
            "Drip, drip. I like the sound of it.",
            "Rain! Somewhere there’s a second rainbow now.",
        ])),
        ("swallows", Many(&[
            "Swallows! Summer is officially here.",
            "So fast. I couldn’t deliver like that.",
        ])),
        ("stork", Many(&[
            "A stork! Someone’s getting a delivery. Not my department.",
            "Look, a stork. Long legs, long trip.",
        ])),
        ("ladybird", Many(&[
            "A ladybird! Seven spots. I counted twice.",
            "Ladybirds bring luck. I’ll take some for the mail.",
        ])),
        ("squirrel", Many(&[
            "A squirrel! There goes my acorn.",
            "Hey, that was… fine. Enjoy it, little one.",
            "Quick as express mail. Quicker, even.",
        ])),
        ("hedgehog", Many(&[
            "Got you, little one! No need to roll up. Here, a nut for you.",
            "A hedgehog! Easy now, nobody is hunting you. A walnut for the road?",
            "Don’t be shy. Take this nut. The walnut tree has plenty more.",
        ])),
        ("windfall", Many(&[
            "Something fell! Finders keepers. Unless the squirrel finds it first.",
            "Plop. Autumn is dropping things again.",
            "That one’s ripe. The tree agrees with me.",
        ])),
        ("tend", Many(&[
            "A little water for everyone. Drink up!",
            "Growing nicely. Keep it up, you lot.",
            "A gardener’s round: water, weed, admire.",
        ])),
        ("season", Group(&[
            ("christmas", One("Ho ho ho! A hat for the season.")),
            ("newyear", One("Happy new year! Fresh calendar, fresh me.")),
            ("halloween", One("Boo! Just a pumpkin. Happy Halloween.")),
            ("valentine", One("Happy Valentine’s! You’re loved, you know.")),
        ])),
    ])),
    // 2.0.0: his greetings for the feasts of the year (almanac.rs gives the day; the key is the feast's name).
    // "{n}" in Hanukkah's line is the candle.
    ("occasions", Group(&[
        ("newYearsEve", One("Last day of the year! Thank you for this one, {name}.")),
        ("epiphany", One("Three Kings’ Day! I followed the star. It led here.")),
        ("piDay", One("Happy Pi Day! 3.14 slices for me, please.")),
        ("stPatrick", One("Happy St Patrick’s Day! May your calendar be lucky.")),
        ("springBegins", One("Spring begins today! The flowers got the memo.")),
        ("nowruz", One("Nowruz Mubarak! A happy new year and a fresh spring.")),
        ("unicornDay", One("It’s Unicorn Day! My day. No big deal. Okay, big deal.")),
        ("vaisakhi", One("Happy Vaisakhi! A good harvest to you.")),
        ("earthDay", One("Happy Earth Day! It’s a good planet. Let’s keep it.")),
        ("mayDay", One("Happy May Day! The maypole is up.")),
        ("beeDay", One("It’s World Bee Day! Three cheers for the bees.")),
        ("summerBegins", One("Summer begins! The longest day. Use it well.")),
        ("autumnBegins", One("Autumn begins today. Time for leaves and tea.")),
        ("coffeeDay", One("It’s International Coffee Day! Finally, my holiday.")),
        ("stMartin", One("St Martin’s Day! I brought my lantern.")),
        ("stNicholas", One("St Nicholas was here! Something’s in the boot.")),
        ("winterBegins", One("Winter begins! The shortest day. Longer ones from now.")),
        ("christmas", One("Merry Christmas, {name}! Peace and good cheer.")),
        ("carnival", One("Helau and Alaaf! It’s carnival. I’m dressed as a unicorn.")),
        ("easter", One("Happy Easter, {name}! I hid six eggs. Badly.")),
        ("pentecost", One("Happy Pentecost! A day of good spirit.")),
        ("mothersDay", One("It’s Mother’s Day! A call would be a nice delivery.")),
        ("harvest", One("Harvest festival! Thanks for all that grew.")),
        ("advent1", One("First Advent! One candle is burning.")),
        ("advent2", One("Second Advent! Two candles now.")),
        ("advent3", One("Third Advent! Three candles. Nearly there.")),
        ("advent4", One("Fourth Advent! All four candles are lit.")),
        ("purim", One("Happy Purim! Chag Purim Sameach.")),
        ("passover", One("Happy Passover! Chag Pesach Sameach.")),
        ("roshHashanah", One("Shanah Tovah! A good and sweet new year.")),
        ("sukkot", One("Happy Sukkot! Chag Sameach.")),
        ("hanukkah", One("Happy Hanukkah! Candle number {n} is burning.")),
        ("ramadan", One("Ramadan Mubarak! A blessed month to you.")),
        ("eidFitr", One("Eid Mubarak! A happy Eid al-Fitr.")),
        ("eidAdha", One("Eid Mubarak! A blessed Eid al-Adha.")),
        ("lunarNewYear", One("Happy Lunar New Year! Luck and health to you.")),
        ("holi", One("Happy Holi! Colours everywhere. I’m already rainbow.")),
        ("vesak", One("Happy Vesak! Peace to all beings.")),
        ("midAutumn", One("Happy Mid-Autumn Festival! Look at that moon.")),
        ("diwali", One("Happy Diwali! May the lights bring you joy.")),
        ("hempDay", One("That? A little hemp plant. For rope. Very sturdy rope.")),
        ("kingsDay", One("Fijne Koningsdag! Orange scarf on, of course.")),
        ("dayOfTheDead", One("Feliz Día de Muertos! Today we remember the ones we love.")),
    ])),
    // What he says about a flower that is out, and about a constellation that is up.
    ("blooms", Group(&[
        ("snowdrop", One("Snowdrops! The first ones through the snow.")),
        ("crocus", One("The crocuses are out. Spring is on its way.")),
        ("narcissus", One("Daffodils! Little suns on stalks.")),
        ("tulip", One("The tulips are open. Very smart, all in a row.")),
        ("bearGarlic", One("Wild garlic is in bloom. Smell that?")),
        ("comfrey", One("Comfrey! The bumblebees love it.")),
        ("rose", One("The roses are blooming. I’d stop and smell them.")),
        ("foxglove", One("Foxgloves! Pretty to look at. Not for eating.")),
        ("hydrangea", One("Hydrangeas. Big, blue and a little bit proud.")),
        ("sunflower", One("A sunflower! It follows the sun. I follow the mail.")),
        ("carrot", One("Carrots! Don’t count them. One may go missing.")),
        ("blueBasil", One("My African blue basil is in bloom. The bees think it’s theirs.")),
        ("dandelion", One("Dandelions! Some call them weeds. The bees and I disagree.")),
        ("tomatoGreen", One("The tomatoes are climbing their rod. Still green. Patience.")),
        ("tomato", One("The tomatoes are red! Warm from the sun is how they’re best.")),
        ("cherryBlossom", One("Cherry blossom! Pink snow, the good kind.")),
        ("cherries", One("The cherries are ripe. One for you, one for me.")),
        ("apples", One("The apples are ripe! Mind your head. They do fall.")),
        ("forgetMeNot", One("Forget-me-nots! As if I could forget you.")),
        ("plum", One("The plums are purple and ripe. Plum cake season!")),
        ("grapes", One("The grapes are ripe. Green, sweet, and just out of reach.")),
        ("pinecone", One("A pinecone. I’m keeping it. Don’t ask why.")),
        ("mushroom", One("Mushrooms are up! They come overnight, and never where I expect them.")),
    ])),
    // 2.0.0: what he says while he keeps his garden in shape
    ("garden", Group(&[
        ("sprout", One("Something is coming up! I planted it, so I know what. I’m not telling.")),
        ("vase", One("I cut a few flowers for the vase. The rest are for the bees.")),
        ("stock", One("My winter stock: nuts and apples, over at the edge. The squirrel and I have a deal.")),
        ("seeds", One("There go the dandelion seeds! Make a wish. I made mine.")),
        ("tidy", One("Faded and cut back. See you next year, old friends.")),
    ])),
    ("harvest", Group(&[
        ("carrot", One("Carrot harvest! One for the crate, one for me.")),
        ("tomato", One("The tomatoes are coming in. Red, ripe and warm from the sun.")),
        ("plum", One("Picking plums. The crate is filling up.")),
        ("cherries", One("Cherry picking! The high ones are for the birds.")),
        ("apples", One("Apple harvest. The crate smells like autumn.")),
        ("grapes", One("The grapes are coming down. Sweet work.")),
        ("raspberry", One("Raspberry picking. Most of them make it into the crate.")),
        ("blackberry", One("Picking blackberries. Purple hooves are part of the job.")),
        ("zucchini", One("Zucchini harvest. Again! They go on the pile at the edge.")),
        ("pumpkin", One("The pumpkins are in. Both on the pile. Winter can come.")),
        ("jerusalemArtichoke", One("Digging up Jerusalem artichokes. Knobbly, muddy, delicious.")),
    ])),
    ("sky", Group(&[
        ("orion", One("That’s Orion. Three stars in a row: his belt.")),
        ("taurus", One("Taurus, the Bull. The red eye is Aldebaran.")),
        ("gemini", One("Gemini, the Twins: Castor and Pollux, side by side.")),
        ("canisMajor", One("The Great Dog. Sirius is the brightest star there is.")),
        ("leo", One("Leo, the Lion. A spring sky, that one.")),
        ("plough", One("The Plough! Follow its edge and you find north.")),
        ("bootes", One("Boötes, the Herdsman. The bright one is Arcturus.")),
        ("lyra", One("Lyra, the little harp. Vega is its bright star.")),
        ("cygnus", One("Cygnus, the Swan, flying down the Milky Way.")),
        ("aquila", One("Aquila, the Eagle. Altair is its eye.")),
        ("scorpius", One("Scorpius! The red heart is Antares.")),
        ("pegasus", One("Pegasus, the winged horse. A cousin of mine.")),
        ("cassiopeia", One("Cassiopeia: a W of five stars. Easy to find.")),
        ("southernCross", One("The Southern Cross. Small, but it points south.")),
        ("fullMoon", One("The moon is full tonight. Look how bright.")),
        ("lunarEclipse", One("Look at the moon: the Earth’s shadow is taking a bite. A lunar eclipse!")),
        ("bloodMoon", One("A blood moon! The whole moon is in our shadow, and it glows copper red.")),
        ("solarEclipse", One("A solar eclipse! The moon is nibbling at the sun. Never look straight at it!")),
        ("annularEclipse", One("A ring of fire! The moon sits right in the middle of the sun.")),
        ("totalEclipse", One("Totality! The sun is gone behind the moon. I have goosebumps on my horn.")),
        ("mercury", One("Low over there: Mercury. Hard to catch, that one. Lucky us.")),
        ("venus", One("That very bright one is Venus. No star shines like that.")),
        ("mars", One("The reddish one is Mars. It doesn’t twinkle: that’s how you tell a planet.")),
        ("jupiter", One("That steady bright light is Jupiter, the biggest planet of them all.")),
        ("saturn", One("The pale golden one is Saturn. The rings need a telescope, sadly.")),
    ])),
    // 2.0.0: what he tells about a thing around him when it is clicked (nature.rs: `tell`). {n} in the sun's lines is
    // the time of day.
    ("tell", Group(&[
        ("sun", Many(&[
            "It’s {n}. The sun never hurries, and it’s never late.",
            "{n}, says the sun. A good time to do one thing well.",
            "By the sun it’s {n}. Still time for a good idea.",
            "The sun says {n}. It rose for you today, you know.",
            "{n}. That light left the sun eight minutes ago, just to get to you.",
            "It’s {n}. The sun shows up every single day. So do you.",
        ])),
        ("moon", Many(&[
            "The moon has no light of its own. It passes on what it gets. Lovely job.",
            "Same moon for everyone on Earth tonight. I like that thought.",
            "The moon moves whole oceans, quietly. Gentle can be strong.",
            "It always shows us the same face. A loyal one, the moon.",
            "Even when you see a sliver, the whole moon is there. Same goes for you.",
            "Twelve people have walked up there. Start small, aim high.",
        ])),
        ("orion", Many(&[
            "Orion’s shoulder is Betelgeuse, a red giant. His foot is Rigel, blue and fierce.",
            "Below Orion’s belt hangs a mist where new stars are born. Right now!",
            "Orion can be seen from every country on Earth. A hunter we all share.",
        ])),
        ("taurus", Many(&[
            "The little cluster in Taurus is the Pleiades. Good eyes count seven stars.",
            "Aldebaran means ‘the follower’. It follows the Pleiades across the sky.",
            "It seems people painted this bull on a cave wall 17,000 years ago. Same stars.",
        ])),
        ("gemini", Many(&[
            "Castor looks like one star. It’s six, dancing around each other.",
            "The Twins stick together through every night. Good friends do that.",
            "In December, shooting stars seem to pour out of Gemini.",
        ])),
        ("canisMajor", Many(&[
            "Sirius is close, as stars go: its light took under nine years to get here.",
            "Sirius twinkles in every colour when it stands low. Look closely!",
            "The Great Dog follows Orion across the sky. Loyal for thousands of years.",
        ])),
        ("leo", Many(&[
            "Leo’s heart is Regulus, ‘the little king’. It spins once in sixteen hours.",
            "See the backwards question mark? That’s the Lion’s mane.",
            "When Leo climbs the evening sky, spring isn’t far.",
        ])),
        ("plough", Many(&[
            "The second star in the handle is a double. Sharp eyes see both. Try it!",
            "Seen from the north, the Plough never sets. It circles the pole all night.",
            "The Plough is part of the Great Bear. The handle is her tail.",
        ])),
        ("bootes", Many(&[
            "Arcturus is the brightest star of the northern sky. Warm orange, see?",
            "Follow the Plough’s handle in an arc and you land on Arcturus.",
            "Boötes looks like a kite. The Herdsman flies one, I’m sure of it.",
        ])),
        ("lyra", Many(&[
            "Vega was the north star once. In about 12,000 years it will be again.",
            "Lyra is the harp of Orpheus. His music made even stones listen.",
            "Vega, Deneb and Altair make the Summer Triangle. Vega is the bright corner.",
        ])),
        ("cygnus", Many(&[
            "Deneb, the Swan’s tail, is far: its light left well over a thousand years ago.",
            "The Swan’s head is Albireo: in a telescope, a gold star and a blue one.",
            "Some call the Swan the Northern Cross. I see wings, wide open.",
        ])),
        ("aquila", Many(&[
            "Altair spins so fast it bulges in the middle. Once round in nine hours!",
            "Altair is a neighbour: about seventeen light years away.",
            "The Eagle and the Swan fly along the Milky Way together.",
        ])),
        ("scorpius", Many(&[
            "Antares means ‘rival of Mars’. Both are red; only one is a planet.",
            "Antares is so big that the whole orbit of Mars would fit inside it.",
            "Scorpius and Orion are never in the sky together. An old quarrel.",
        ])),
        ("pegasus", Many(&[
            "The Great Square is the body of Pegasus. Seen from the north, he flies upside down.",
            "Near Pegasus is a faint smudge: the Andromeda galaxy. A trillion suns.",
            "A horse with wings. Nobody told him it can’t be done.",
        ])),
        ("cassiopeia", Many(&[
            "Cassiopeia sits opposite the Plough, with the pole star between them.",
            "In 1572 a new star flared up in Cassiopeia, bright enough to see by day.",
            "W or M? Depends on the hour. It’s all in how you look at things.",
        ])),
        ("southernCross", Many(&[
            "The Southern Cross is on five countries’ flags. Small things can mean a lot.",
            "The dark patch beside the Cross is the Coalsack: a cloud of dust.",
            "Sailors steered by the Southern Cross for centuries. It still works.",
        ])),
        ("mercury", Many(&[
            "A year on Mercury lasts 88 days. Imagine all the birthdays!",
            "Mercury is the quickest planet. Small and fast: I can relate.",
            "Mercury never strays far from the sun. Catching it takes luck and timing.",
        ])),
        ("venus", Many(&[
            "Venus is the evening star and the morning star. Same planet, two shifts.",
            "A day on Venus is longer than its year. No need to rush, it says.",
            "Venus is wrapped in clouds. That’s why it shines so brightly.",
        ])),
        ("mars", Many(&[
            "Mars has the tallest mountain we know, more than twice as high as Everest.",
            "There are robots driving on Mars right now. People built them. Imagine!",
            "Mars is red from rust. Even rust can look beautiful from afar.",
        ])),
        ("jupiter", Many(&[
            "Jupiter has a storm bigger than Earth. It has raged for centuries.",
            "With binoculars you can see four of Jupiter’s moons. Galileo did, in 1610.",
            "Jupiter catches many a comet that might have headed our way. Thanks!",
        ])),
        ("saturn", Many(&[
            "Saturn is so light it would float in water. You’d need a big tub.",
            "Saturn’s rings are ice, from dust grains to chunks as big as houses.",
            "Saturn takes 29 years to go round the sun. Good things take time.",
        ])),
        ("snowdrop", Many(&[
            "Snowdrops push through frozen ground. Small, and nothing stops them.",
            "The first flower of the year. Somebody has to start, the snowdrop thinks.",
            "Snowdrops carry their own antifreeze. Frost doesn’t bother them.",
        ])),
        ("crocus", Many(&[
            "Crocuses open in the sun and close when it clouds over. Sensible.",
            "The first bees of the year come for the crocus. Breakfast is served.",
            "Saffron comes from a crocus. Three threads per flower, picked by hand.",
        ])),
        ("narcissus", Many(&[
            "Daffodils come back every spring, and each year there are more.",
            "A daffodil turns towards the light. Good habit.",
            "Daffodils: spring’s own little trumpets. Ta-daa!",
        ])),
        ("tulip", Many(&[
            "Tulips keep growing in the vase and bend towards the light.",
            "Once a single tulip bulb cost as much as a house. Today: a smile.",
            "Tulips close at night and open in the morning. Rest matters.",
        ])),
        ("bearGarlic", Many(&[
            "Wild garlic. You smell it before you see it. Makes a fine pesto!",
            "Wild garlic carpets whole woods in spring. Bears love it after winter.",
            "Wild garlic is gone by summer. It makes the most of its weeks.",
        ])),
        ("comfrey", Many(&[
            "Comfrey is the bumblebees’ favourite café. Open all summer.",
            "Comfrey roots reach deep and bring up what other plants can’t get.",
            "Gardeners make plant feed from comfrey. It gives back more than it takes.",
        ])),
        ("rose", Many(&[
            "Roses have been grown for 5,000 years. Some things never go out of style.",
            "Thorns and all, people love roses. Nobody has to be perfect.",
            "A rose opens when it’s ready, and not a day before.",
        ])),
        ("foxglove", Many(&[
            "Bumblebees climb right inside the foxglove bells. The spots show the way.",
            "Foxglove: lovely to look at, not to nibble. Heart medicine is made from it.",
            "A foxglove takes two years to flower. Worth the wait.",
        ])),
        ("hydrangea", Many(&[
            "Hydrangeas turn blue or pink with the soil they stand in.",
            "A hydrangea head is dozens of little flowers. Teamwork.",
            "Hydrangeas are thirsty. They droop, get a drink, and stand right up again.",
        ])),
        ("sunflower", Many(&[
            "Young sunflowers follow the sun all day. Grown ones greet the morning.",
            "A sunflower head is a thousand tiny flowers in a perfect spiral.",
            "Sunflowers grow as tall as they dare. So should you.",
        ])),
        ("carrot", Many(&[
            "Carrots do their best work out of sight. Many of us do.",
            "Carrots were purple once. Orange came later, thanks to Dutch gardeners.",
            "Carrots: good for the eyes, they say. And for unicorns, I say.",
        ])),
        ("blueBasil", Many(&[
            "African blue basil flowers for months and never sets seed. All for the bees.",
            "The bees’ favourite, my basil. I counted twelve at once. Roughly.",
            "Rub a leaf: basil with a hint of camphor. The purple is free.",
        ])),
        ("dandelion", Many(&[
            "A dandelion grows through tarmac if it must. Respect.",
            "Every bit of a dandelion is edible. And the bees love it in spring.",
            "One dandelion clock holds a hundred little parachutes.",
            "A weed is just a plant nobody invited. The dandelion came anyway.",
        ])),
        ("tomato", Many(&[
            "Tomato plants like to be stroked. It makes them sturdy. Truly!",
            "A tomato is a fruit that works as a vegetable. Flexible.",
            "Green today, red soon. Ripening can’t be rushed.",
            "Tomatoes came from the Andes. Long trip, warm welcome.",
        ])),
        ("plumTree", Many(&[
            "My plum tree. Blossom in April, shade in July, plums in September.",
            "A plum tree can live fifty years and fruit for most of them.",
            "The white bloom on a plum is its own raincoat. Clever fruit.",
        ])),
        ("forgetMeNot", Many(&[
            "Forget-me-nots. Small flowers with a big request.",
            "Each forget-me-not has a tiny yellow ring: a landing sign for bees.",
            "Forget-me-nots sow themselves. Next year they’re back, I promise.",
        ])),
        ("cherry", Many(&[
            "Cherry blossom lasts a week or two. So people stop and look. Good.",
            "In Japan, whole towns picnic under the cherry blossom. I’d bring cake.",
            "First blossom, then cherries. The birds and I have an agreement.",
        ])),
        ("appleTree", Many(&[
            "An apple seed never grows the same apple twice. Every tree is new.",
            "There are more than 7,000 kinds of apple. I’m working my way through.",
            "Apples float: a quarter of an apple is air. A light snack!",
        ])),
        ("vine", Many(&[
            "A vine can grow for a hundred years. Old vines give the best grapes.",
            "Vines climb by holding on with little curls. One grip at a time.",
            "Grapes take the whole summer to turn sweet. Patience, hooves off.",
        ])),
        ("pinecone", Many(&[
            "A pine cone closes in the rain and opens when it’s dry. My weather station.",
            "Count the spirals on a pine cone: 8 and 13. Nature likes those numbers.",
            "I keep this cone because it’s pretty. Reason enough.",
        ])),
        // (mushrooms, each kind with a line that holds for all of them; and a petal of the cherry blossom)
        ("porcini", Many(&[
            "A porcini! Fat stem, brown cap. The one everybody hopes to find.",
            "Porcini grow with trees, root to root. Good partnerships last.",
            "Under the ground, fungi link the trees together. A forest internet!",
        ])),
        ("parasol", Many(&[
            "A parasol mushroom opens like an umbrella. Some grow as wide as a plate.",
            "A young parasol looks like a drumstick. Give it two days.",
            "A mushroom is only the fruit. The real thing lives underground, and it’s huge.",
        ])),
        ("champignon", Many(&[
            "Field mushrooms, white as buttons. They like a meadow after warm rain.",
            "Field mushrooms sometimes grow in a circle. People call it a fairy ring.",
            "Only pick mushrooms you know for sure. I ask a friend who knows.",
            "Mushrooms pop up overnight. Some things just need the right weather.",
        ])),
        ("petal", Many(&[
            "Cherry petals fall for barely a week. That’s why people stop to look.",
            "Blossom snow! Every petal that falls makes room for a cherry.",
            "A falling petal takes its time. No hurry on the way down.",
        ])),
        // (the beds at the sides of his card)
        ("daisy", Many(&[
            "Daisies close at night and open with the sun. Day’s eye: that’s where the name is from.",
            "A daisy is hundreds of tiny flowers pretending to be one. Teamwork.",
            "Mow the lawn and the daisies come right back. Small and unstoppable.",
        ])),
        ("hyacinth", Many(&[
            "Hyacinths. You smell them before you see them.",
            "A hyacinth bulb sleeps all winter and wakes up like this. Worth the wait.",
            "A hyacinth is a whole bouquet on a single stem. Efficient.",
        ])),
        ("chives", Many(&[
            "Chives. Snip them and they grow back, again and again.",
            "Chive flowers are edible. They taste like a polite onion.",
            "The bees love chive blossom. I love chives on buttered bread.",
        ])),
        ("thyme", Many(&[
            "Thyme is tiny, tough and smells of summer. Size isn’t everything.",
            "Thyme likes poor soil and full sun. It thrives on very little.",
            "Brush past the thyme and the whole corner smells good.",
        ])),
        ("fieldClover", Many(&[
            "Field clover: small yellow heads, low in the grass. Easy to miss, worth a look.",
            "Clover feeds the soil it grows in. It leaves the place better than it found it.",
            "Three leaves are plenty. Luck is mostly showing up anyway.",
        ])),
        ("phacelia", Many(&[
            "Phacelia. Gardeners call it the bee’s friend, and the bees agree.",
            "Phacelia uncurls its flowers one by one, like a tiny fern frond.",
            "Sow phacelia on bare soil, and a few weeks later it hums.",
        ])),
        ("lemonBalm", Many(&[
            "Lemon balm. Rub a leaf and your fingers smell of lemon all day.",
            "Lemon balm tea calms the nerves. I drink it before big deliveries.",
            "Bees love lemon balm. Its name, Melissa, even means honey bee.",
        ])),
        ("mint", Many(&[
            "Mint. Give it a corner and it takes the garden. Ambition!",
            "Fresh mint in cold water: summer in a glass.",
            "Mint spreads underground, where nobody sees it. Quiet progress still counts.",
        ])),
        ("dill", Many(&[
            "Dill grows tall and feathery, then opens little yellow umbrellas.",
            "Swallowtail caterpillars love dill. I always sow a bit extra for them.",
            "Dill and cucumbers. Some friendships just work.",
        ])),
        ("nettle", Many(&[
            "Nettles sting, yes. But peacock butterflies couldn’t grow up without them.",
            "Nettle soup, nettle tea, nettle cloth. The most useful weed there is.",
            "I leave the nettles in their corner. The caterpillars need a nursery.",
        ])),
        ("raspberry", Many(&[
            "Raspberries! Each one is about a hundred tiny fruits holding together.",
            "A ripe raspberry slips right off. If you have to pull, it isn’t ready.",
            "Raspberries fruit on last year’s canes. Good things take a second summer.",
        ])),
        ("blackberry", Many(&[
            "Blackberries. The best ones are always just out of reach.",
            "Brambles guard their berries with thorns. I pick politely.",
            "Red means wait, black means now. Blackberries are honest about it.",
        ])),
        ("nasturtium", Many(&[
            "Nasturtium climbs anything you give it. Leaves, flowers, seeds: all edible.",
            "Water rolls off a nasturtium leaf in pearls. Staying dry is an art.",
            "A handful of nasturtium seeds in May, and by August the corner is orange.",
        ])),
        ("zucchini", Many(&[
            "Zucchini. Look away for two days and it’s the size of my leg.",
            "One zucchini plant feeds a family. Two feed the neighbours as well.",
            "Zucchini flowers are edible too. This plant just keeps on giving.",
        ])),
        ("pumpkin", Many(&[
            "A pumpkin starts as one flat little seed. Give things time.",
            "Pumpkins keep all winter in a cool spot. Soup for months!",
            "A pumpkin vine wanders off wherever it likes, and still gets there.",
        ])),
        ("walnutTree", Many(&[
            "A walnut tree can take ten years to bear its first nut. Some things are planted for later.",
            "Walnut trees stand for a hundred years and more. I’m only passing through.",
            "Green catkins in spring, walnuts in autumn. A generous tree.",
        ])),
        ("leafPile", Many(&[
            "That pile is the hedgehog’s winter bed. Leaves and branches, stacked with care.",
            "A tidy pile of leaves keeps a hedgehog warm until spring. I leave it alone.",
            "Shh. Somebody is asleep in there until April.",
        ])),
        ("hedgehogHole", Many(&[
            "The hedgehog lives down there, at the foot of the walnut tree.",
            "A front door at ground level. The hedgehog likes it that way.",
            "In summer the nettles hide its door. Nobody knocks.",
        ])),
        ("squirrelHole", Many(&[
            "That hole is the squirrel’s. Every nut it finds ends up in there.",
            "The squirrel’s pantry. I’m not allowed to look inside.",
            "High up, dry, and full of nuts. A good address.",
        ])),
        ("jerusalemArtichoke", Many(&[
            "Jerusalem artichoke: a sunflower’s cousin with its treasure underground.",
            "Not from Jerusalem, and not an artichoke. It tastes good anyway.",
            "Leave one tuber in the soil and it comes back next year. And the year after.",
        ])),
        ("bee", Many(&[
            "A bee visits a thousand flowers for one drop of honey. Small steps count.",
            "Bees tell each other where the flowers are, by dancing.",
            "One in three bites of our food is thanks to bees. Thank you, bees!",
            "A bee flies at 25 km an hour and still finds her way home.",
            "Bees never work alone. That’s their whole secret.",
        ])),
        ("queenBee", Many(&[
            "A bumblebee queen. She slept through the winter alone, under the ground.",
            "This queen starts her whole colony by herself. Every nest begins with one.",
            "A bumblebee queen can fly in the cold. She shivers herself warm first.",
        ])),
        ("butterfly", Many(&[
            "A butterfly tastes with its feet. Imagine walking through a bakery.",
            "It was a caterpillar not long ago. Change can turn out well.",
            "Butterfly wings are covered in tiny scales, like roof tiles.",
        ])),
        ("brimstone", Many(&[
            "A brimstone! The first butterfly of the year, and it lives a whole year.",
            "The brimstone spends the winter outdoors, under ivy. Tough little thing.",
        ])),
        ("tortoiseshell", Many(&[
            "A small tortoiseshell. Its caterpillars grew up on stinging nettles.",
            "The tortoiseshell winters in sheds and attics. Maybe in yours.",
        ])),
        ("peacock", Many(&[
            "A peacock butterfly! The eyes on its wings scare off birds.",
            "Disturb a peacock butterfly and it hisses with its wings. Honest.",
        ])),
        ("orangeTip", Many(&[
            "An orange-tip. Only the gentlemen wear the orange.",
            "Orange-tips fly for a few weeks in spring. Lucky you saw one.",
        ])),
        ("white", Many(&[
            "A cabbage white. Simple outfit, always in style.",
            "Whites see colours we can’t. Their wings look quite different to them.",
        ])),
        ("blue", Many(&[
            "A common blue, no bigger than a thumbnail. Small can be splendid.",
            "The blue’s caterpillars are looked after by ants. Friends in low places.",
        ])),
        ("swallowtail", Many(&[
            "A swallowtail! One of the biggest butterflies around. What a visitor.",
            "Swallowtails love carrot leaves. So that’s why it came to my garden.",
        ])),
        ("paintedLady", Many(&[
            "A painted lady. She may have flown here all the way from Africa.",
            "Painted ladies cross deserts and seas on wings the size of a stamp.",
        ])),
        ("admiral", Many(&[
            "A red admiral. In autumn it feasts on fallen fruit.",
            "The red admiral flies south for the winter, like the birds.",
        ])),
        ("ladybird", Many(&[
            "A ladybird eats fifty aphids a day. My roses say thank you.",
            "The spots don’t tell her age. She has had them all along.",
            "A ladybird landing on you brings luck, they say. Hold still.",
            "A ladybird unfolds her wings in a tenth of a second. Like origami.",
        ])),
        ("swallow", Many(&[
            "Swallows fly here from Africa every spring, and find the same nest again.",
            "A swallow drinks in flight, skimming the water. No time to land.",
            "Swallows flying high: fine weather. Flying low: take an umbrella.",
        ])),
        ("stork", Many(&[
            "Storks come back to the same nest every year and add a little more to it.",
            "A stork has no song. It clatters its bill instead. Works just as well.",
            "Storks glide on warm air for hours without a wingbeat. Work smart.",
        ])),
        ("cranes", Many(&[
            "Cranes fly in a V and take turns at the front. Nobody leads all the way.",
            "You hear cranes before you see them. They call to stay together.",
            "Cranes dance, just for joy. Good idea, actually.",
        ])),
        ("bat", Many(&[
            "A bat eats a few thousand midges a night. Good neighbour.",
            "Bats see with their ears. There’s more than one way to find your way.",
            "Bats are the only mammals that truly fly. Nobody told them they couldn’t.",
            "A bat sleeps upside down. Whatever works, I say.",
        ])),
        ("squirrel", Many(&[
            "The squirrel forgets where it hid half its nuts. That’s how forests grow.",
            "A squirrel’s tail is blanket, umbrella and balance pole in one.",
            "The squirrel and I have a deal: it takes the nuts, I keep the apples.",
            "Squirrels get ready for winter all autumn long. A little every day.",
        ])),
        ("hedgehog", Many(&[
            "A hedgehog carries about five thousand spines, and never pricks itself.",
            "Hedgehogs sleep through the winter. A sensible plan, really.",
            "A hedgehog walks a mile or more each night, looking for supper.",
        ])),
        ("firefly", Many(&[
            "Fireflies make light without heat. Nobody has built a better lamp.",
            "Each kind of firefly blinks its own rhythm, so the right one finds it.",
            "A little light goes a long way in the dark.",
        ])),
        ("apple", Many(&[
            "A windfall apple. Too good to leave lying.",
            "An apple a day! I’m well ahead of schedule.",
            "Fallen fruit feeds hedgehogs, butterflies and unicorns.",
        ])),
        ("plum", Many(&[
            "A ripe plum drops by itself. That’s the tree saying: ready.",
            "Plums: one for now, one for the cake.",
            "Dried, a plum is a prune. I like them best fresh off the ground.",
        ])),
        ("hazelnut", Many(&[
            "A hazelnut. Hazel flowers in deep winter, before anything else dares.",
            "Hazelnuts keep all winter in their shell. Nature’s tin can.",
            "One hazelnut can become a whole hedge. Give it thirty years.",
        ])),
        ("acorn", Many(&[
            "Every mighty oak was once a nut that held its ground.",
            "An oak makes its first acorns after forty years. Then by the thousand.",
            "Jays bury acorns and forget some. Half the oaks were planted by birds.",
        ])),
        ("walnut", Many(&[
            "A walnut looks like a little brain, and it’s good for yours.",
            "A walnut tree takes ten years to bear. Plant one for somebody.",
            "Hard shell, good heart. I know people like that.",
        ])),
        ("chestnut", Many(&[
            "A conker, fresh from its shell. Nothing shines like that.",
            "Chestnuts come wrapped in spikes. The good stuff is well protected.",
            "Put a conker in your pocket. It’s good company on a grey day.",
        ])),
        ("stock", Many(&[
            "My winter stock. A little put aside makes the cold months friendly.",
            "Nuts and apples for the winter. I gathered a few every day.",
            "This pile is for sharing. The squirrel knows where it is.",
        ])),
        ("vase", Many(&[
            "Fresh from the garden. A few flowers make any desk better.",
            "I cut these this morning. They’re for you, really.",
            "A vase of flowers: a small holiday for the eyes.",
        ])),
        ("crate", Many(&[
            "Today’s harvest. Everything in here grew a little every day.",
            "A full crate! Months of patience, picked in a minute.",
            "The crate is for sharing. There’s always more than one can eat.",
        ])),
        ("can", Many(&[
            "My watering can. A little every day beats a flood on Sunday.",
            "Water the roots, not the leaves. Gardening rule number one.",
            "Plants never say thank you. They just grow. That’s enough.",
        ])),
        ("snowman", Many(&[
            "I built him myself. He’s a good listener.",
            "A snowman doesn’t last. That’s why you build him today.",
            "Carrot nose! From my own garden, of course.",
        ])),
        ("snow", Many(&[
            "No two snowflakes are alike, and each one has six sides.",
            "Snow makes the world quiet. It really does swallow sound.",
            "Under the snow the garden sleeps. Resting is part of growing.",
            "One flake weighs nothing. Together they bend trees.",
        ])),
        ("rain", Many(&[
            "The garden drinks. No rain, no flowers.",
            "A raindrop falls at about 30 km an hour. No hurry.",
            "Rain smells good because the soil answers. It has a name: petrichor.",
            "After rain, everything is a little greener. Wait and see.",
        ])),
        ("leaf", Many(&[
            "A tree lets go of its leaves to get through the winter. Clever, not sad.",
            "The yellow was in the leaf all summer. Autumn only uncovers it.",
            "Fallen leaves are next year’s soil. Nothing is wasted.",
        ])),
        ("seed", Many(&[
            "A dandelion seed can fly for miles. Off you go, little one!",
            "Each seed carries a whole plant inside. Travelling light.",
            "Make a wish! That’s what the seeds are for.",
        ])),
        ("mug", Many(&[
            "My mug. Coffee first, then the big ideas.",
            "A warm mug in the hooves and the day looks friendlier.",
            "A break isn’t lost time. It’s when the good thoughts catch up.",
        ])),
        ("letter", Many(&[
            "A letter! Somebody thought of somebody. That’s the best mail.",
            "I carry every letter as if it were the important one. It might be.",
        ])),
        ("fireworks", Many(&[
            "Fireworks! A whole new year, and nothing written in it yet.",
            "Every rocket is a wish with a fuse. What’s yours?",
        ])),
        ("star", Many(&[
            "The star of the Three Kings. They followed it a very long way.",
            "Follow your star, the Kings would say. It worked for them.",
        ])),
        ("redLantern", Many(&[
            "A red lantern for the Lunar New Year. Red brings luck.",
            "Lanterns light the way into the new year. Happy travels!",
        ])),
        ("streamers", Many(&[
            "Streamers! Carnival is for being silly on purpose.",
            "Paper streamers. Throw one and the day is a party.",
        ])),
        ("orangeBunting", Many(&[
            "Orange pennants for King’s Day. A whole country wears orange today.",
            "King’s Day! Music, markets in every street, and orange everywhere.",
        ])),
        ("hemp", Many(&[
            "A little hemp plant, just for today. It makes fine rope, too.",
            "Hemp grows faster than almost anything. Rope, cloth, paper: all from this.",
        ])),
        ("mask", Many(&[
            "A mask for Purim. Today you may be whoever you like.",
            "Purim is for dressing up, sharing sweets and making noise. My kind of day.",
        ])),
        ("colours", Many(&[
            "Holi colours! Today everyone is every colour.",
            "Coloured powder for Holi. Spring is welcomed with a splash.",
        ])),
        ("pie", Many(&[
            "A pie for Pi Day: 3.14159… and it never ends. Unlike the pie.",
            "Pi goes on forever and never repeats. The pie is round: that’s the link.",
        ])),
        ("shamrock", Many(&[
            "A shamrock for St Patrick’s Day. Three leaves; a fourth would be pure luck.",
            "Shamrock green. Today everyone is a little Irish.",
        ])),
        ("sprouts", Many(&[
            "Sprouted greens for Nowruz: the new year begins with spring itself.",
            "Sabzeh! Fresh sprouts for a fresh year. Nowruz Mubarak.",
        ])),
        ("crescentLantern", Many(&[
            "A fanoos, a lantern for Ramadan. It lights the evenings.",
            "Ramadan lanterns glow when the day’s fast ends. A warm light.",
        ])),
        ("crescentStar", Many(&[
            "Crescent and star for Eid. The new moon starts the feast.",
            "Eid Mubarak! Today is for family, sweets and best clothes.",
        ])),
        ("matzah", Many(&[
            "Matzah for Passover: bread baked in a hurry, on the way to freedom.",
            "Flat bread, big story. Passover is about setting out.",
        ])),
        ("crown", Many(&[
            "A crown for Unicorn Day. Yes, that’s a real day. It’s mine.",
            "Unicorn Day! Believe in one impossible thing before breakfast.",
        ])),
        ("wheat", Many(&[
            "Wheat for Vaisakhi, the harvest festival of Punjab.",
            "A sheaf of wheat: a field’s whole year, tied with a string.",
        ])),
        ("globe", Many(&[
            "Our planet. The only one with gardens, as far as we know.",
            "Earth from far away: a small blue marble. Worth looking after.",
        ])),
        ("maypole", Many(&[
            "A maypole! People have danced around it for centuries to welcome May.",
            "Ribbons round the maypole: everyone holds one, and a pattern appears.",
        ])),
        ("lotus", Many(&[
            "A lotus for Vesak. It grows out of the mud and comes up spotless.",
            "The lotus closes at night and opens clean every morning.",
        ])),
        ("bouquet", Many(&[
            "Flowers for Mother’s Day. Have you called her?",
            "A bouquet says it without words. Mums understand.",
        ])),
        ("hive", Many(&[
            "A beehive for World Bee Day. Fifty thousand bees, one family.",
            "In a hive everyone has a job, and the jobs change with age.",
        ])),
        ("dove", Many(&[
            "A dove for Pentecost. It stands for peace, almost everywhere.",
            "Doves find their way home from hundreds of miles away.",
        ])),
        ("appleHoney", Many(&[
            "Apple and honey for Rosh Hashanah: for a sweet new year.",
            "Dip the apple in the honey and wish for a good year. Shana tova!",
        ])),
        ("lulav", Many(&[
            "A lulav and a citron for Sukkot, the feast of the harvest huts.",
            "For Sukkot people eat under a roof of branches and see the stars.",
        ])),
        ("basket", Many(&[
            "A harvest basket. Everything in it started as a seed.",
            "Harvest festival: time to say thank you for a full table.",
        ])),
        ("mooncakes", Many(&[
            "Mooncakes for the Mid-Autumn Festival, shared under the full moon.",
            "A mooncake is cut into pieces: one for everybody at the table.",
        ])),
        ("diyas", Many(&[
            "Diyas for Diwali: little oil lamps, one in every window.",
            "Diwali is the festival of lights. Light wins over dark, it says.",
        ])),
        ("ofrenda", Many(&[
            "An ofrenda: candles, marigolds and bread for those we remember.",
            "On the Day of the Dead, nobody who is remembered is really gone.",
        ])),
        ("paperLantern", Many(&[
            "A paper lantern for St Martin. Children carry them through the dark.",
            "St Martin shared his cloak with a stranger. Half was enough for both.",
        ])),
        ("wreath", Many(&[
            "The Advent wreath: one more candle each Sunday until Christmas.",
            "Four candles, four weeks. Waiting can be the nice part.",
        ])),
        ("boot", Many(&[
            "A boot for St Nicholas. Put it out tonight and look inside tomorrow.",
            "St Nicholas fills clean boots, they say. I polished mine twice.",
        ])),
        ("menorah", Many(&[
            "A menorah for Hanukkah: one more light every evening, eight nights long.",
            "Oil for one day lasted eight. Sometimes a little is enough.",
        ])),
        ("tree", Many(&[
            "My Christmas tree. I decorated it myself. The top was tricky.",
            "A fir stays green all winter. That’s why it’s the Christmas tree.",
        ])),
    ])),
];

impl Entry {
    /// The entry under this name, when this one holds more keys.
    pub fn get(&self, name: &str) -> Option<&'static Entry> {
        match self {
            Group(entries) => entries.iter().find(|(key, _)| *key == name).map(|(_, entry)| entry),
            _ => None,
        }
    }

    /// The one line, when this is one.
    pub fn one(&self) -> Option<&'static str> {
        match self {
            One(text) => Some(text),
            _ => None,
        }
    }
}

/// `texts[name]`.
pub fn entry(name: &str) -> Option<&'static Entry> {
    TEXTS.iter().find(|(key, _)| *key == name).map(|(_, entry)| entry)
}

/// What a key of his lines names: "content" is `texts.content`, "reactions.poke" is `texts.reactions.poke`.
pub fn lookup(key: &str) -> Option<&'static Entry> {
    if key.find('.').is_some_and(|dot| dot > 0) {
        let mut parts = key.split('.');
        let (group, name) = (parts.next()?, parts.next()?);
        entry(group)?.get(name)
    } else {
        entry(key)
    }
}

/// The line the first greeting of the day adds (0 is Sunday).
pub fn weekday(day: u32) -> Option<&'static str> {
    entry("weekday")?.get(&day.to_string())?.one()
}

/// The line for a season he dresses up for.
pub fn season(name: &str) -> Option<&'static str> {
    entry("reactions")?.get("season")?.get(name)?.one()
}

#[cfg(test)]
mod tests {
    //! The checks of tests/herbert-texts.test.mjs: every reaction has lines (or is marked quiet), lines fit the
    //! bubble, placeholders are only {name} and {n}, no list repeats a line, nothing looks like an email address, and
    //! the key list and the catalogs on disk hold every line.

    use std::collections::{BTreeSet, HashSet};

    use serde_json::Value as Json;

    use super::*;
    use crate::herbert::reactions::{REACTIONS, reaction};

    /// Every line with where it stands ("texts.reactions.poke[3]").
    fn lines() -> Vec<(String, &'static str)> {
        fn walk(entries: &'static [(&'static str, Entry)], path: &str, found: &mut Vec<(String, &'static str)>) {
            for (name, entry) in entries {
                let path = format!("{path}.{name}");
                match entry {
                    One(text) => found.push((path, text)),
                    Many(list) => found.extend(list.iter().enumerate().map(|(index, text)| (format!("{path}[{index}]"), *text))),
                    Group(entries) => walk(entries, &path, found),
                }
            }
        }
        let mut found = Vec::new();
        walk(TEXTS, "texts", &mut found);
        found
    }

    fn many(key: &str) -> &'static [&'static str] {
        match lookup(key) {
            Some(Many(list)) => list,
            other => panic!("{key} is no list: {other:?}"),
        }
    }

    fn on_disk(name: &str) -> Json {
        let path = format!("{}/../../locales/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    #[test]
    fn every_reaction_has_lines_unless_it_is_quiet() {
        for reaction in REACTIONS {
            if reaction.quiet {
                continue;
            }
            match lookup(&format!("reactions.{}", reaction.name)) {
                None => panic!("no texts for reaction \"{}\"", reaction.name),
                Some(Many(list)) => assert!(!list.is_empty(), "empty list for \"{}\"", reaction.name),
                Some(_) => {}
            }
        }
    }

    #[test]
    fn every_text_key_under_reactions_is_a_known_reaction() {
        let Some(Group(reactions)) = entry("reactions") else { panic!("no reactions") };
        for (name, _) in *reactions {
            assert!(*name == "season" || reaction(name).is_some(), "texts.reactions.{name} has no reaction");
        }
    }

    #[test]
    fn lines_fit_the_bubble_and_use_only_name_and_n() {
        let placeholder = regex::Regex::new(r"\{[^}]*\}").unwrap();
        let address = regex::Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[a-z]{2,}").unwrap();
        for (path, text) in lines() {
            let length = text.encode_utf16().count();
            assert!(length <= 90, "{path} is {length} characters: \"{text}\"");
            for found in placeholder.find_iter(text) {
                assert!(found.as_str() == "{name}" || found.as_str() == "{n}", "{path} uses {}", found.as_str());
            }
            assert!(!address.is_match(text), "{path} looks like an address");
            assert_eq!(text, crate::i18n::normalize(text), "{path} has stray spaces");
        }
    }

    /// A click on anything around him gets an answer: every thing nature_art.rs and sky.rs mark has its lines, and
    /// more than one.
    #[test]
    fn he_has_something_to_tell_about_everything_around_him() {
        use crate::herbert::{
            almanac::{self, Butterfly},
            nature_art as art, sky,
        };
        let mut things = vec!["sun", "moon", "bee", "queenBee", "butterfly", "ladybird", "swallow", "stork", "cranes", "bat", "squirrel", "firefly", "stock", "vase", "crate", "can", "snowman", "snow", "rain", "leaf", "seed", "mug", "apple", "letter"];
        things.extend(sky::CONSTELLATIONS.iter().map(|one| one.name));
        things.extend(sky::PLANETS.iter().map(|planet| planet.name()));
        things.extend(almanac::TIMES.iter().map(|time| art::plant_thing(time.0)));
        things.extend(["porcini", "parasol", "champignon", "petal", "walnutTree", "hedgehog", "leafPile", "hedgehogHole", "squirrelHole"]);
        things.extend(almanac::WINDFALL.iter().map(|falling| art::windfall_thing(falling.0)));
        things.extend(art::tests::ALL_SYMBOLS.iter().map(|symbol| art::symbol_thing(*symbol)));
        things.extend([Butterfly::Brimstone, Butterfly::Tortoiseshell, Butterfly::Peacock, Butterfly::OrangeTip, Butterfly::White, Butterfly::Blue, Butterfly::Swallowtail, Butterfly::PaintedLady, Butterfly::Admiral].map(art::butterfly_thing));
        for thing in &things {
            assert!(matches!(lookup(&format!("tell.{thing}")), Some(Many(list)) if list.len() >= 2), "nothing to tell about {thing}");
        }
        // (and no lines for a thing that is not there)
        let Some(Group(told)) = entry("tell") else { panic!("no tell") };
        for (thing, _) in *told {
            assert!(things.contains(thing), "lines for {thing}, which nothing is marked as");
        }
        // The sun tells the time: each of its lines has the place for it.
        assert!(many("tell.sun").iter().all(|line| line.contains("{n}")));
    }

    #[test]
    fn no_list_repeats_a_line() {
        fn check(entries: &'static [(&'static str, Entry)], path: &str) {
            for (name, entry) in entries {
                match entry {
                    Many(list) => assert_eq!(list.iter().collect::<HashSet<_>>().len(), list.len(), "{path}.{name} repeats a line"),
                    Group(entries) => check(entries, &format!("{path}.{name}")),
                    One(_) => {}
                }
            }
        }
        check(TEXTS, "texts");
    }

    #[test]
    fn the_greetings_have_eleven_lines_each_and_the_encouragements_twenty_five() {
        for key in ["greetingMorning", "greetingAfternoon", "greetingEvening", "greetingNight"] {
            assert_eq!(many(key).len(), 11, "{key}");
        }
        assert_eq!(many("encouragements").len(), 25);
    }

    #[test]
    fn the_key_list_on_disk_matches_the_texts() {
        let on_disk = on_disk("herbert-keys.json");
        let on_disk: Vec<&str> = on_disk.as_array().expect("a list").iter().map(|key| key.as_str().expect("a text")).collect();
        let expected: BTreeSet<String> = lines().into_iter().map(|(_, text)| crate::i18n::normalize(text)).filter(|text| !text.is_empty()).collect();
        // (the list on disk is sorted the way JavaScript sorts English; here it is compared line by line, either way)
        assert_eq!(on_disk.len(), expected.len(), "herbert-keys.json holds another number of lines than the texts");
        for key in &on_disk {
            assert!(expected.contains(*key), "herbert-keys.json has a line the texts do not have: \"{key}\"");
        }
        for text in &expected {
            assert!(on_disk.contains(&text.as_str()), "herbert-keys.json misses \"{text}\"");
        }
    }

    #[test]
    fn every_line_is_translated_in_every_catalog() {
        for language in ["de", "nl", "fr", "es", "it"] {
            let catalog = on_disk(&format!("{language}.json"));
            for (path, text) in lines() {
                if text.is_empty() {
                    continue;
                }
                assert!(catalog[text].as_str().is_some_and(|translation| !translation.is_empty()), "{language}.json has no translation for {path}: \"{text}\"");
            }
        }
    }

    #[test]
    fn his_surroundings_have_their_lines() {
        use crate::herbert::{almanac, sky};
        // every feast he greets for (two are only shown: the eggs before Easter, and New Year's Day, which has its
        // older line), every plant, every constellation
        for name in almanac::OCCASIONS.iter().chain(&almanac::MORE_OCCASIONS) {
            let line = lookup(&format!("occasions.{name}"));
            if ["easterEggs", "newYearsDay"].contains(name) {
                assert!(line.is_none(), "{name} has a line nobody says");
            } else {
                assert!(matches!(line, Some(One(text)) if !text.is_empty()), "no greeting for {name}");
            }
        }
        let Some(Group(greetings)) = entry("occasions") else { panic!("no occasions") };
        assert_eq!(greetings.len(), almanac::OCCASIONS.len() + almanac::MORE_OCCASIONS.len() - 2);
        assert!(matches!(lookup("blooms.mushroom"), Some(One(text)) if !text.is_empty()), "nothing to say about the mushrooms");
        // (what grows at the sides, beyond his frame, he does not announce)
        for (plant, _, _) in almanac::TIMES.iter().filter(|(plant, _, _)| !plant.at_the_side()) {
            assert!(matches!(lookup(&format!("blooms.{}", plant.name())), Some(One(text)) if !text.is_empty()), "nothing to say about {plant:?}");
        }
        // what he picks into his crate, and the five things he says about his garden work
        for (plant, _, _) in almanac::TIMES.iter().filter(|(plant, _, _)| plant.gives() == almanac::Yield::Fruit) {
            assert!(matches!(lookup(&format!("harvest.{}", plant.name())), Some(One(text)) if !text.is_empty()), "nothing to say about the harvest of {plant:?}");
        }
        for name in ["sprout", "vase", "stock", "seeds", "tidy"] {
            assert!(matches!(lookup(&format!("garden.{name}")), Some(One(text)) if !text.is_empty()), "nothing to say about {name}");
        }
        // every planet, and every kind of eclipse
        for name in sky::PLANETS.iter().map(|planet| planet.name()).chain(["lunarEclipse", "bloodMoon", "solarEclipse", "annularEclipse", "totalEclipse"]) {
            assert!(matches!(lookup(&format!("sky.{name}")), Some(One(text)) if !text.is_empty()), "nothing to say about {name}");
        }
        for constellation in &sky::CONSTELLATIONS {
            assert!(matches!(lookup(&format!("sky.{}", constellation.name)), Some(One(text)) if !text.is_empty()), "nothing to say about {}", constellation.name);
        }
    }

    #[test]
    fn keys_are_found_the_way_he_asks_for_them() {
        assert!(matches!(lookup("content"), Some(Many(_))));
        assert!(matches!(lookup("reactions.poke"), Some(Many(_))));
        assert!(matches!(lookup("reactions.hum"), Some(One(""))));
        assert!(matches!(lookup("reactions.season"), Some(Group(_))));
        assert!(matches!(lookup("talkingSample"), Some(One("Express delivery, straight across the rainbow bridge!"))));
        assert!(lookup("reactions.nothing").is_none() && lookup("nothing.poke").is_none() && lookup("nothing").is_none());
        assert_eq!(weekday(0), Some("Happy Sunday, {name}. Rest counts as progress."));
        assert_eq!(weekday(6), Some("Happy Saturday! The bridge runs, you don’t have to."));
        assert_eq!(weekday(7), None);
        assert_eq!(season("halloween"), Some("Boo! Just a pumpkin. Happy Halloween."));
        assert_eq!(season("summer"), None);
    }
}
