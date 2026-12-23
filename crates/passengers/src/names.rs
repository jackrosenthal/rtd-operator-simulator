//! Given names by generation, and family names, for the region's communities.

use crate::person::Gender;

/// Family background, used only to pick a plausible name, languages, and
/// features.  Behavior never depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heritage {
    European,
    Latino,
    Black,
    EastAfrican,
    EastAsian,
    Vietnamese,
    SouthAsian,
    MiddleEastern,
    Native,
}

type Names = &'static [&'static str];

const OLDER_WOMEN: Names = &[
    "Dorothy", "Barbara", "Patricia", "Carol", "Judith", "Marilyn", "Shirley", "Joyce", "Beverly",
    "Donna", "Peggy", "Sharon", "Gloria", "Ruth", "Janet", "Loretta", "Connie", "Diane",
];
const OLDER_MEN: Names = &[
    "Robert", "Gerald", "Larry", "Dennis", "Walter", "Harold", "Raymond", "Leroy", "Roger",
    "Eugene", "Wayne", "Clifford", "Glenn", "Ronald", "Marvin", "Stanley", "Earl", "Douglas",
];
const ADULT_WOMEN: Names = &[
    "Jennifer",
    "Amy",
    "Heather",
    "Nicole",
    "Stephanie",
    "Erin",
    "Kristen",
    "Tara",
    "Megan",
    "Lauren",
    "Rachel",
    "Andrea",
    "Danielle",
    "Holly",
    "Kelsey",
    "Brooke",
    "Monica",
    "Shannon",
    "April",
    "Tiffany",
];
const ADULT_MEN: Names = &[
    "Jason", "Brian", "Eric", "Kevin", "Scott", "Travis", "Ryan", "Derek", "Kyle", "Aaron",
    "Justin", "Nathan", "Corey", "Brandon", "Todd", "Jeremy", "Shane", "Marcus", "Greg", "Tyler",
];
const YOUNG_WOMEN: Names = &[
    "Emma", "Olivia", "Madison", "Chloe", "Harper", "Zoe", "Avery", "Lily", "Maya", "Piper",
    "Hazel", "Addison", "Riley", "Nora", "Ellie", "Quinn",
];
const YOUNG_MEN: Names = &[
    "Aiden", "Liam", "Mason", "Logan", "Caleb", "Owen", "Wyatt", "Eli", "Carter", "Hudson", "Finn",
    "Jaxon", "Levi", "Miles", "Cole", "Henry",
];
const NEUTRAL: Names = &[
    "Rowan", "Sage", "Alex", "Jordan", "River", "Casey", "Emerson", "Kai", "Robin", "Ash",
];

const LATINA: Names = &[
    "María",
    "Guadalupe",
    "Rosa",
    "Leticia",
    "Yolanda",
    "Alejandra",
    "Verónica",
    "Gabriela",
    "Marisol",
    "Daniela",
    "Ximena",
    "Valeria",
    "Carmen",
    "Silvia",
    "Angélica",
    "Lucía",
];
const LATINO: Names = &[
    "José", "Luis", "Miguel", "Carlos", "Jesús", "Rafael", "Héctor", "Javier", "Ernesto", "Diego",
    "Mateo", "Ángel", "Raúl", "Santiago", "Arturo", "Manuel",
];
const BLACK_WOMEN: Names = &[
    "Denise", "Keisha", "Latoya", "Monique", "Ebony", "Tanisha", "Yvonne", "Imani", "Nia",
    "Jasmine", "Aaliyah", "Simone", "Renee", "Tamika",
];
const BLACK_MEN: Names = &[
    "Darnell", "Tyrone", "Andre", "Reggie", "Terrence", "Malik", "Jamal", "Isaiah", "DeShawn",
    "Curtis", "Xavier", "Maurice", "Elijah", "Cedric",
];
const EAST_AFRICAN_WOMEN: Names = &[
    "Almaz",
    "Selam",
    "Hiwot",
    "Tigist",
    "Bethlehem",
    "Hodan",
    "Fadumo",
    "Saba",
    "Meron",
];
const EAST_AFRICAN_MEN: Names = &[
    "Dawit", "Yonas", "Abebe", "Tesfaye", "Bereket", "Abdi", "Mohamed", "Samuel", "Haile",
];
const EAST_ASIAN_WOMEN: Names = &[
    "Mei", "Li Na", "Xiu", "Grace", "Jin", "Min-ji", "Hana", "Sun-hee", "Amy",
];
const EAST_ASIAN_MEN: Names = &[
    "Wei", "Jun", "David", "Hao", "Min-jun", "Kenji", "Sung", "Peter", "Ming",
];
const VIETNAMESE_WOMEN: Names = &[
    "Linh", "Hương", "Thảo", "Mai", "Lan", "Trang", "Ngọc", "Kim",
];
const VIETNAMESE_MEN: Names = &[
    "Minh", "Tuấn", "Hùng", "Dũng", "Khoa", "Long", "Bảo", "Thành",
];
const SOUTH_ASIAN_WOMEN: Names = &[
    "Priya", "Anjali", "Sunita", "Sita", "Deepa", "Kavya", "Maya",
];
const SOUTH_ASIAN_MEN: Names = &[
    "Raj", "Bikash", "Arjun", "Suresh", "Anil", "Prakash", "Rohan",
];
const MIDDLE_EASTERN_WOMEN: Names = &[
    "Fatima", "Layla", "Noor", "Zahra", "Amina", "Rania", "Mariam",
];
const MIDDLE_EASTERN_MEN: Names = &["Ahmed", "Omar", "Khalid", "Yusuf", "Ali", "Hassan", "Karim"];

const EUROPEAN_FAMILY: Names = &[
    "Miller", "Anderson", "Larson", "Sullivan", "Becker", "Novak", "Hansen", "Peterson", "Murphy",
    "Kowalski", "Schmidt", "Thompson", "Fischer", "Bennett", "Walsh", "Carlson", "Hoffman", "Reed",
    "Marino", "Ellis", "Petrov", "Dawson", "Whitaker", "Olson", "Barnes",
];
const LATINO_FAMILY: Names = &[
    "Martínez",
    "García",
    "Trujillo",
    "Archuleta",
    "Hernández",
    "López",
    "Sandoval",
    "Vigil",
    "Ortiz",
    "Ramírez",
    "Montoya",
    "Chávez",
    "Gallegos",
    "Flores",
    "Quintana",
    "Maestas",
];
const BLACK_FAMILY: Names = &[
    "Washington",
    "Jefferson",
    "Coleman",
    "Banks",
    "Freeman",
    "Brooks",
    "Gaines",
    "Robinson",
    "Hayes",
    "Mosley",
    "Jackson",
    "Tate",
    "Bryant",
    "Holloway",
];
const EAST_AFRICAN_FAMILY: Names = &[
    "Tadesse", "Bekele", "Haile", "Gebre", "Hassan", "Warsame", "Alemu", "Kidane",
];
const EAST_ASIAN_FAMILY: Names = &[
    "Chen", "Wang", "Kim", "Park", "Liu", "Lee", "Tanaka", "Zhang", "Choi",
];
const VIETNAMESE_FAMILY: Names = &["Nguyễn", "Trần", "Lê", "Phạm", "Võ", "Đặng"];
const SOUTH_ASIAN_FAMILY: Names = &[
    "Sharma", "Gurung", "Patel", "Adhikari", "Rai", "Singh", "Tamang",
];
const MIDDLE_EASTERN_FAMILY: Names =
    &["Haddad", "Al-Sayed", "Rahimi", "Khalil", "Nasser", "Karimi"];
const NATIVE_FAMILY: Names = &[
    "Begay",
    "Yazzie",
    "Whitehorse",
    "Tsosie",
    "Red Cloud",
    "Benally",
    "Eagle Feather",
];

pub(crate) fn given(h: Heritage, g: Gender, age: u8) -> Names {
    if g == Gender::Nonbinary {
        return NEUTRAL;
    }
    let woman = g == Gender::Woman;
    match h {
        Heritage::Latino if woman => LATINA,
        Heritage::Latino => LATINO,
        Heritage::Black if woman => BLACK_WOMEN,
        Heritage::Black => BLACK_MEN,
        Heritage::EastAfrican if woman => EAST_AFRICAN_WOMEN,
        Heritage::EastAfrican => EAST_AFRICAN_MEN,
        Heritage::EastAsian if woman => EAST_ASIAN_WOMEN,
        Heritage::EastAsian => EAST_ASIAN_MEN,
        Heritage::Vietnamese if woman => VIETNAMESE_WOMEN,
        Heritage::Vietnamese => VIETNAMESE_MEN,
        Heritage::SouthAsian if woman => SOUTH_ASIAN_WOMEN,
        Heritage::SouthAsian => SOUTH_ASIAN_MEN,
        Heritage::MiddleEastern if woman => MIDDLE_EASTERN_WOMEN,
        Heritage::MiddleEastern => MIDDLE_EASTERN_MEN,
        Heritage::European | Heritage::Native => match (age, woman) {
            (62.., true) => OLDER_WOMEN,
            (62.., false) => OLDER_MEN,
            (25..62, true) => ADULT_WOMEN,
            (25..62, false) => ADULT_MEN,
            (_, true) => YOUNG_WOMEN,
            (_, false) => YOUNG_MEN,
        },
    }
}

pub(crate) fn family(h: Heritage) -> Names {
    match h {
        Heritage::European => EUROPEAN_FAMILY,
        Heritage::Latino => LATINO_FAMILY,
        Heritage::Black => BLACK_FAMILY,
        Heritage::EastAfrican => EAST_AFRICAN_FAMILY,
        Heritage::EastAsian => EAST_ASIAN_FAMILY,
        Heritage::Vietnamese => VIETNAMESE_FAMILY,
        Heritage::SouthAsian => SOUTH_ASIAN_FAMILY,
        Heritage::MiddleEastern => MIDDLE_EASTERN_FAMILY,
        Heritage::Native => NATIVE_FAMILY,
    }
}
