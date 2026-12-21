//! Herbert's drawing: the markup his frame is built from, exactly as herbert.js wrote it (the window's CSS and the
//! comparison with the old window both go by it).
//!
//! Upstream: src/renderer/herbert/herbert.js (SVG, and the innerHTML of the root in createHerbert).

/// What comes before the drawing: the speech bubble, and the stage the drawing stands on.
pub const BEFORE: &str = concat!(r#"<div class="herbert-bubble" role="status" aria-live="polite"><span class="herbert-bubble-text"></span></div>"#, r#"<div class="herbert-stage">"#,);

/// What comes after it: the end of the stage, and the small button that brings him back when he was sent away.
pub const AFTER: &str = concat!(
    r#"</div>"#,
    r#"<button class="herbert-return" type="button" aria-label="Bring Herbert back" title="Bring Herbert back">"#,
    r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7 16 L10 4 L13 16 Z"/><path d="M8.5 11 L11.5 10 M9.2 8 L11 7.5"/></svg></button>"#,
);

// viewBox 0 0 200 170. Eyes sit at y≈68 — look() uses that for the gaze origin.
// Plush style: front view, a horse's head — tall skull, muzzle at the bottom, eyes
// high and wide apart, tall ears — a big horn, a mane to the shoulders, a small
// round body with the courier bag. Props and hats are drawn hidden and shown by class.
pub const SVG: &str = concat!(
    r##"<svg viewBox="0 0 200 170" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" focusable="false">"##,
    r##"<defs>"##,
    r##"<linearGradient id="hb-mane" x1="0" y1="0" x2="1" y2="1">"##,
    r##"<stop offset="0" stop-color="#ff9ad5"/><stop offset=".55" stop-color="#b48cff"/><stop offset="1" stop-color="#8ad1ff"/>"##,
    r##"</linearGradient>"##,
    r##"<linearGradient id="hb-horn" x1="0" y1="0" x2="0" y2="1">"##,
    r##"<stop offset="0" stop-color="#ffe9a3"/><stop offset="1" stop-color="#ffb347"/>"##,
    r##"</linearGradient>"##,
    r##"<linearGradient id="hb-body" x1="0" y1="0" x2="0" y2="1">"##,
    r##"<stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#efe8fb"/>"##,
    r##"</linearGradient>"##,
    r##"<clipPath id="hb-eye"><circle r="8.5"/></clipPath>"##,
    r##"</defs>"##,

    // night sky: tiny stars and a shooting star, only at night
    r##"<g class="sky">"##,
    r##"<circle class="star" cx="14" cy="18" r="1.2"/><circle class="star" cx="38" cy="8" r="0.9"/><circle class="star" cx="178" cy="14" r="1.1"/>"##,
    r##"<circle class="star" cx="190" cy="40" r="0.8"/><circle class="star" cx="8" cy="60" r="0.9"/><circle class="star" cx="164" cy="4" r="0.8"/>"##,
    r##"<g class="prop prop-shooting"><path class="shooting-tail" d="M186 4 L160 22"/><circle class="shooting-head" cx="160" cy="22" r="2"/></g>"##,
    r##"</g>"##,

    r##"<ellipse class="ground" cx="100" cy="163" rx="46" ry="5"/>"##,
    r##"<g class="pumpkin"><ellipse cx="42" cy="156" rx="13" ry="10"/><path class="pumpkin-rib" d="M36 147 C33 152 33 160 36 165 M48 147 C51 152 51 160 48 165"/><path class="pumpkin-stem" d="M42 146 C42 142 44 141 46 140"/><path class="pumpkin-face" d="M36 153 l3 3 l-6 0 z M45 153 l3 3 l-6 0 z M35 160 q7 5 14 0"/></g>"##,

    // 1.0.6: about half as big again and thicker inwards (bands 10 wide, radii 90–55.5 instead of 66–48 at 5;
    // the outer edge stays clear of the frame's corners, the inner one comes close to his shoulders),
    // a touch brighter, with a glow (herbert.css)
    r##"<g class="rainbow">"##,
    r##"<path d="M10 150 A90 90 0 0 1 190 150" stroke="#ff9dba"/>"##,
    r##"<path d="M21.5 150 A78.5 78.5 0 0 1 178.5 150" stroke="#ffd977"/>"##,
    r##"<path d="M33 150 A67 67 0 0 1 167 150" stroke="#9adbff"/>"##,
    r##"<path d="M44.5 150 A55.5 55.5 0 0 1 155.5 150" stroke="#d3b6ff"/>"##,
    r##"</g>"##,

    r##"<g class="pose"><g class="jitter">"##,

    r##"<g class="tail-pivot"><path class="tail part" data-part="tail" d="M134 128 C156 118 166 138 152 148 C162 156 150 168 136 160 C146 152 142 140 130 138 Z"/></g>"##,

    r##"<path class="body part" data-part="belly" d="M100 112 C128 112 138 130 136 146 C134 160 118 162 100 162 C82 162 66 160 64 146 C62 130 72 112 100 112 Z"/>"##,
    r##"<path class="scarf" d="M72 114 C84 122 116 122 128 114 L130 122 C116 132 84 132 70 122 Z"/><path class="scarf scarf-end" d="M76 120 L70 142 L80 140 L82 122 Z"/>"##,
    r##"<path class="strap" d="M78 122 Q100 140 124 150"/>"##,

    r##"<g class="arm arm-left"><rect class="leg" x="80" y="138" width="13" height="22" rx="6"/><rect class="hoof" x="80" y="153" width="13" height="8" rx="4"/>"##,
    r##"<g class="held held-apple" transform="translate(86 160)"><circle class="apple-body" r="6"/><path class="apple-leaf" d="M0 -6 C2 -9 5 -9 6 -7 C4 -6 2 -6 0 -6 Z"/><path class="apple-bite" d="M4 -3 a3 3 0 0 0 0 5"/></g>"##,
    r##"<g class="held held-letter" transform="translate(84 160)"><rect x="-10" y="-8" width="20" height="14" rx="1.5"/><path class="env-fold" d="M-10 -8 l10 8 l10 -8"/><path class="letter-lines" d="M-6 1 h12 M-6 4 h8"/></g>"##,
    r##"</g>"##,
    r##"<g class="arm arm-right"><rect class="leg" x="107" y="138" width="13" height="22" rx="6"/><rect class="hoof" x="107" y="153" width="13" height="8" rx="4"/>"##,
    r##"<g class="held held-cup" transform="translate(114 160)"><path class="cup-body" d="M-6 -7 h12 l-1.5 11 h-9 Z"/><path class="cup-handle" d="M6 -4 a3.5 3.5 0 0 1 0 7"/><path class="steam" d="M-3 -10 q2 -3 0 -6 M1 -10 q2 -3 0 -6"/></g>"##,
    r##"</g>"##,

    r##"<g class="bag part" data-part="bag">"##,
    r##"<rect x="116" y="136" width="20" height="15" rx="4"/>"##,
    r##"<rect class="bag-flap" x="116" y="136" width="20" height="6" rx="3"/>"##,
    r##"<rect class="envelope" x="121" y="143" width="10" height="6.5" rx="1"/>"##,
    r##"<path class="envelope-fold" d="M121 143 l5 4 l5 -4"/>"##,
    r##"<g class="badge" transform="translate(136 136)"><circle r="6"/><text text-anchor="middle" dy="2.4"></text></g>"##,
    r##"<g class="busy" transform="translate(116 136)"><circle r="5.5"/><path d="M-3 0 a3 3 0 1 1 3 3" class="busy-arc"/></g>"##,
    r##"</g>"##,

    r##"<g class="neck"><g class="head">"##,
    r##"<path class="mane mane-back" d="M62 70 C56 34 92 18 118 24 C140 30 150 58 142 86 C136 70 128 60 118 56 L70 60 Z"/>"##,
    r##"<path class="mane mane-neck" d="M130 60 C150 66 152 96 140 118 C138 100 132 86 124 78 Z"/>"##,
    r##"<path class="mane mane-neck" d="M70 62 C50 70 48 100 60 118 C62 100 66 88 76 80 Z"/>"##,

    r##"<g class="ear ear-left part" data-part="ear"><path class="ear-outer" d="M72 48 C62 32 64 14 72 12 C80 12 86 32 84 50 Z"/><path class="ear-inner" d="M74 44 C68 32 70 20 73 19 C77 20 81 34 80 46 Z"/></g>"##,
    r##"<g class="ear ear-right part" data-part="ear"><path class="ear-outer" d="M128 48 C138 32 136 14 128 12 C120 12 114 32 116 50 Z"/><path class="ear-inner" d="M126 44 C132 32 130 20 127 19 C123 20 119 34 120 46 Z"/></g>"##,

    r##"<g class="horn part" data-part="horn"><path class="horn-cone" d="M91 40 L109 40 L100 2 Z"/>"##,
    r##"<path class="horn-stripe" d="M94 32 L107 29"/><path class="horn-stripe" d="M95.5 24 L105.5 21.5"/><path class="horn-stripe" d="M97.5 15 L103.5 13.5"/>"##,
    r##"<g transform="translate(113 8)"><path class="horn-sparkle" d="M0 -5 L1.3 -1.3 L5 0 L1.3 1.3 L0 5 L-1.3 1.3 L-5 0 L-1.3 -1.3 Z"/></g></g>"##,

    r##"<path class="face part" data-part="face" d="M68 64 C68 38 132 38 132 64 C132 86 124 110 100 114 C76 110 68 86 68 64 Z"/>"##,

    r##"<path class="snout part" data-part="nose" d="M82 92 C82 82 118 82 118 92 C118 104 108 110 100 110 C92 110 82 104 82 92 Z"/>"##,
    r##"<ellipse class="nostril" cx="92" cy="98" rx="2.4" ry="1.6" transform="rotate(-20 92 98)"/><ellipse class="nostril" cx="108" cy="98" rx="2.4" ry="1.6" transform="rotate(20 108 98)"/>"##,
    r##"<ellipse class="cheek" cx="75" cy="84" rx="6.5" ry="4"/><ellipse class="cheek" cx="125" cy="84" rx="6.5" ry="4"/>"##,

    r##"<path class="mane mane-front" d="M80 46 C84 30 104 26 116 36 C106 36 100 42 102 50 C96 46 90 46 86 48 C84 45 82 47 80 46 Z"/>"##,

    // hats sit on the forelock
    r##"<g class="hats">"##,
    r##"<g class="hat hat-santa"><path class="santa-body" d="M78 44 C84 22 112 16 130 30 L124 36 C110 28 92 32 86 46 Z"/><path class="santa-brim" d="M76 46 C90 36 112 34 126 40 L124 46 C110 42 92 44 80 52 Z"/><circle class="santa-pom" cx="131" cy="29" r="4.5"/></g>"##,
    r##"<g class="hat hat-party" transform="rotate(-22 80 46)"><path class="party-cone" d="M70 48 L90 46 L80 10 Z"/><path class="party-stripe" d="M74 38 L87 36 M76 28 L85 26"/><circle class="party-pom" cx="80" cy="10" r="3.2"/></g>"##,
    r##"<g class="hat hat-night"><path class="night-body" d="M76 46 C80 28 104 18 122 24 C134 28 140 44 136 58 L132 54 C130 44 120 34 108 34 C96 34 86 40 82 48 Z"/><path class="night-brim" d="M74 48 C90 38 112 36 128 42 L126 48 C112 44 92 46 78 54 Z"/><circle class="night-pom" cx="137" cy="59" r="4"/></g>"##,
    r##"<g class="hat hat-hearts"><path class="crown-heart" transform="translate(84 40)" d="M0 3 C-5 -2 -2 -7 0 -4 C2 -7 5 -2 0 3 Z"/><path class="crown-heart" transform="translate(100 34)" d="M0 3.5 C-6 -2.5 -2.5 -8 0 -4.5 C2.5 -8 6 -2.5 0 3.5 Z"/><path class="crown-heart" transform="translate(116 40)" d="M0 3 C-5 -2 -2 -7 0 -4 C2 -7 5 -2 0 3 Z"/></g>"##,
    r##"<g class="hat hat-sunglasses"><rect x="73" y="61" width="22" height="14" rx="6"/><rect x="105" y="61" width="22" height="14" rx="6"/><path class="glasses-bridge" d="M95 66 Q100 63 105 66"/><path class="glasses-shine" d="M78 66 l5 -3 M110 66 l5 -3"/></g>"##,
    r##"</g>"##,

    r##"<path class="brow brow-left" d="M77 57 Q84 52 91 56"/>"##,
    r##"<path class="brow brow-right" d="M123 57 Q116 52 109 56"/>"##,

    r##"<g class="eye eye-left" transform="translate(84 68)">"##,
    r##"<circle class="eye-white" r="8.5"/>"##,
    r##"<g class="pupil"><g class="pupil-core"><circle class="iris" r="5.6"/><circle class="glint" cx="-2.1" cy="-2.1" r="2.1"/><circle class="glint" cx="2.2" cy="2.6" r="0.9"/></g></g>"##,
    r##"<path class="eye-dizzy" d="M0 0 m-1 0 a1 1 0 0 1 2 0 a2 2 0 0 1 -4 0 a3 3 0 0 1 6 0 a4 4 0 0 1 -8 0 a5 5 0 0 1 10 0"/>"##,
    r##"<g clip-path="url(#hb-eye)"><circle class="lid" r="10"/></g>"##,
    r##"<path class="eye-happy" d="M-8 1.5 Q0 -8.5 8 1.5"/>"##,
    r##"<path class="eye-sleep" d="M-8 -1 Q0 7.5 8 -1"/>"##,
    r##"</g>"##,
    r##"<g class="eye eye-right" transform="translate(116 68)">"##,
    r##"<circle class="eye-white" r="8.5"/>"##,
    r##"<g class="pupil"><g class="pupil-core"><circle class="iris" r="5.6"/><circle class="glint" cx="-2.1" cy="-2.1" r="2.1"/><circle class="glint" cx="2.2" cy="2.6" r="0.9"/></g></g>"##,
    r##"<path class="eye-dizzy" d="M0 0 m-1 0 a1 1 0 0 1 2 0 a2 2 0 0 1 -4 0 a3 3 0 0 1 6 0 a4 4 0 0 1 -8 0 a5 5 0 0 1 10 0"/>"##,
    r##"<g clip-path="url(#hb-eye)"><circle class="lid" r="10"/></g>"##,
    r##"<path class="eye-happy" d="M-8 1.5 Q0 -8.5 8 1.5"/>"##,
    r##"<path class="eye-sleep" d="M-8 -1 Q0 7.5 8 -1"/>"##,
    r##"</g>"##,

    r##"<g class="mouth">"##,
    r##"<path class="mouth-smile" d="M95 104 Q100 109 105 104"/>"##,
    r##"<ellipse class="mouth-open" cx="100" cy="105.5" rx="3.6" ry="4.4"/>"##,
    r##"<g class="mouth-big"><path d="M92 102.5 Q100 115 108 102.5 Z"/><ellipse class="tongue" cx="100" cy="109.5" rx="3.4" ry="2.2"/></g>"##,
    r##"<path class="mouth-worried" d="M95 107 Q97.5 103.5 100 106.5 Q102.5 109.5 105 105.5"/>"##,
    r##"<ellipse class="mouth-sleep" cx="100" cy="105.5" rx="1.8" ry="2.2"/>"##,
    r##"</g>"##,

    r##"<path class="sweat" d="M138 52 C133 59 132 64 138 66 C144 64 143 59 138 52 Z"/>"##,
    r##"</g></g>"##, // head, neck

    r##"</g></g>"##, // jitter, pose

    r##"<g class="zzz"><text x="146" y="56">z</text><text x="156" y="42">z</text><text x="168" y="26">z</text></g>"##,

    r##"<g class="props">"##,
    r##"<g transform="translate(150 120)"><g class="prop prop-envelope"><rect x="-9" y="-6" width="18" height="12" rx="1.5"/><path class="env-fold" d="M-9 -6 l9 7 l9 -7"/><path class="env-wind" d="M-17 -1 h5 M-20 4 h7"/></g></g>"##,
    r##"<text class="prop prop-mark" x="148" y="46">!</text>"##,
    r##"<text class="prop prop-question" x="146" y="46">?</text>"##,
    r##"<g transform="translate(152 36)"><path class="prop prop-heart" d="M0 7 C-12 -3 -5 -14 0 -8 C5 -14 12 -3 0 7 Z"/></g>"##,
    r##"<g transform="translate(162 46)"><g class="prop prop-clock"><circle r="9"/><path class="clock-hands" d="M0 -5 V0 H4"/><path class="clock-tick" d="M0 -9 v2 M0 7 v2 M-9 0 h2 M7 0 h2"/></g></g>"##,
    r##"<g class="prop prop-notes"><text x="140" y="48">♪</text><text x="154" y="34">♫</text><text x="36" y="56">♪</text></g>"##,
    r##"<g class="prop prop-confetti">"##,
    r##"<rect x="40" y="8" width="5" height="8" rx="1" fill="#ff8fab"/><rect x="70" y="2" width="5" height="8" rx="1" fill="#ffd166"/><rect x="128" y="4" width="5" height="8" rx="1" fill="#8ad1ff"/>"##,
    r##"<rect x="156" y="10" width="5" height="8" rx="1" fill="#b48cff"/><rect x="24" y="30" width="5" height="8" rx="1" fill="#5ad8c2"/><rect x="176" y="34" width="5" height="8" rx="1" fill="#ff8fab"/>"##,
    r##"<circle cx="56" cy="0" r="3" fill="#8ad1ff"/><circle cx="100" cy="-4" r="3" fill="#ffd166"/><circle cx="144" cy="-2" r="3" fill="#ff8fab"/>"##,
    r##"</g>"##,
    r##"<g class="prop prop-thought"><circle cx="134" cy="56" r="2"/><circle cx="142" cy="46" r="3"/><g class="thought-cloud"><ellipse cx="160" cy="28" rx="22" ry="15"/><path class="thought-rainbow" d="M148 34 A12 12 0 0 1 172 34" stroke="#ff8fab"/><path class="thought-rainbow" d="M152 34 A8 8 0 0 1 168 34" stroke="#ffd166"/><path class="thought-rainbow" d="M156 34 A4 4 0 0 1 164 34" stroke="#8ad1ff"/></g></g>"##,
    r##"</g>"##,

    r##"<g class="sparkles">"##,
    r##"<g transform="translate(48 40)"><path class="sparkle" d="M0 -6 L1.6 -1.6 L6 0 L1.6 1.6 L0 6 L-1.6 1.6 L-6 0 L-1.6 -1.6 Z"/></g>"##,
    r##"<g transform="translate(156 32)"><path class="sparkle" d="M0 -5 L1.3 -1.3 L5 0 L1.3 1.3 L0 5 L-1.3 1.3 L-5 0 L-1.3 -1.3 Z"/></g>"##,
    r##"<g transform="translate(38 104)"><path class="sparkle" d="M0 -4 L1 -1 L4 0 L1 1 L0 4 L-1 1 L-4 0 L-1 -1 Z"/></g>"##,
    r##"<g transform="translate(166 86)"><path class="sparkle heart" d="M0 3.5 C-7 -3 -2.5 -9 0 -4.5 C2.5 -9 7 -3 0 3.5 Z"/></g>"##,
    r##"<g transform="translate(34 72)"><path class="sparkle heart" d="M0 2.6 C-5 -2.2 -1.8 -6.6 0 -3.3 C1.8 -6.6 5 -2.2 0 2.6 Z"/></g>"##,
    r##"</g>"##,
    r##"</svg>"##,
);
