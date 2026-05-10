//! Random `<adjective>-<noun>` name generation.
//!
//! Curated lists kept short and friendly: short, common, easy to type, no
//! ambiguous spellings. Used when the user doesn't pass a positional name.

use rand::seq::SliceRandom;
use rand::thread_rng;

/// ~120 short, friendly adjectives.
const ADJECTIVES: &[&str] = &[
    "amber", "ancient", "autumn", "azure", "bold", "brave", "breezy", "bright", "brisk",
    "calm", "candid", "cheery", "clever", "cobalt", "cosmic", "cozy", "crimson", "crisp",
    "curious", "daring", "dawn", "dazzling", "deft", "dusty", "eager", "earnest", "easy",
    "ember", "fancy", "fearless", "feisty", "fleet", "fluffy", "frosty", "gentle", "giddy",
    "glad", "glassy", "glowing", "golden", "graceful", "grand", "happy", "hazel", "hidden",
    "honest", "humble", "icy", "indigo", "ivory", "jade", "jolly", "keen", "kind", "lavender",
    "lively", "loyal", "lucky", "lunar", "maroon", "mellow", "merry", "midnight", "mild",
    "misty", "modest", "moonlit", "mossy", "muted", "nimble", "noble", "olive", "opal",
    "patient", "peachy", "pearl", "plucky", "polite", "proud", "purple", "quiet", "quick",
    "quirky", "rapid", "rosy", "ruby", "rustic", "sandy", "sapphire", "scarlet", "serene",
    "shiny", "silver", "silly", "smooth", "snowy", "solar", "spry", "stellar", "stormy",
    "sturdy", "sunny", "swift", "tame", "tangy", "tawny", "tender", "thrifty", "tidy",
    "tiny", "topaz", "tranquil", "trusty", "twilight", "valiant", "velvet", "vibrant",
    "violet", "vivid", "warm", "whimsical", "windy", "wise", "witty", "woven", "zesty",
];

/// ~120 friendly nouns: animals + concrete objects (no people/places).
const NOUNS: &[&str] = &[
    "acorn", "anchor", "arrow", "badger", "beacon", "bear", "beaver", "beetle", "bison",
    "blossom", "boulder", "bramble", "branch", "breeze", "brook", "buffalo", "butterfly",
    "cactus", "canyon", "cardinal", "cedar", "chestnut", "cloud", "clover", "comet", "cottage",
    "cougar", "cricket", "crystal", "dahlia", "delta", "dolphin", "dragon", "eagle", "echo",
    "elk", "ember", "fennel", "fern", "ferret", "finch", "firefly", "fjord", "forest",
    "fox", "galaxy", "garnet", "geode", "glacier", "glade", "gondola", "grove", "harbor",
    "harvest", "hawk", "heron", "hickory", "horizon", "iris", "ivy", "jaguar", "juniper",
    "kestrel", "lantern", "lark", "lemur", "lily", "lion", "lotus", "lynx", "magnolia",
    "maple", "marble", "marsh", "meadow", "mesa", "moose", "mountain", "narwhal", "nebula",
    "oak", "ocean", "octopus", "opal", "orchid", "otter", "owl", "panda", "panther",
    "pebble", "phoenix", "pine", "planet", "poppy", "puffin", "quartz", "quill", "raccoon",
    "raven", "ridge", "river", "robin", "salmon", "sage", "sapling", "savanna", "shadow",
    "shell", "shore", "silver", "sparrow", "spruce", "stream", "summit", "swallow", "thicket",
    "thistle", "thunder", "tiger", "tundra", "valley", "vine", "vulture", "walrus",
    "willow", "wolf", "woodpecker", "yak", "zinnia",
];

/// Generate a single `<adj>-<noun>` candidate.
pub fn generate() -> String {
    let mut rng = thread_rng();
    let adj = ADJECTIVES.choose(&mut rng).copied().unwrap_or("misty");
    let noun = NOUNS.choose(&mut rng).copied().unwrap_or("otter");
    format!("{adj}-{noun}")
}

/// Generate up to `attempts` unique candidates, returning the first one that
/// satisfies `is_free`. If none are free after `attempts`, returns the last
/// candidate so the caller can fall through to its collision-handling prompt.
pub fn generate_unique<F>(attempts: usize, mut is_free: F) -> String
where
    F: FnMut(&str) -> bool,
{
    let mut last = generate();
    for _ in 0..attempts {
        if is_free(&last) {
            return last;
        }
        last = generate();
    }
    last
}
