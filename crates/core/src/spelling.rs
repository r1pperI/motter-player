//! The same name in Cyrillic and in Latin letters: «лобода» finds LOBODA and "okean" finds «Океан».

fn is_cyrillic(c: char) -> bool {
    ('\u{400}'..='\u{52f}').contains(&c)
}

/// How a small letter is usually written in Latin ones.
fn latin(c: char) -> Option<&'static str> {
    Some(match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'д' => "d",
        'е' | 'э' | 'ё' => "e",
        'є' => "ye",
        'ж' => "zh",
        'з' => "z",
        'и' | 'і' => "i",
        'ї' => "yi",
        'й' | 'ы' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' | 'ў' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' | 'ь' => "",
        'ю' => "yu",
        'я' => "ya",
        _ => return None,
    })
}

fn in_latin(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        match latin(c) {
            Some(letters) => out.push_str(letters),
            None => out.push(c),
        }
    }
    out
}

/// What to search for as well: the words in Latin letters. `None` without Cyrillic ones.
pub fn other(text: &str) -> Option<String> {
    let out = in_latin(text);
    (text.chars().any(is_cyrillic) && out.chars().any(char::is_alphanumeric)).then_some(out)
}

/// Without what differs between ways to write the same sound: Dmitry, Dmitriy and Дмитрий are one.
/// In one pass, because long lists are searched while they are drawn.
fn sound(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let mut letter = [0; 4];
        for l in latin(c).unwrap_or(c.encode_utf8(&mut letter)).chars() {
            let l = match l {
                'w' => 'v',
                'j' | 'y' => 'i',
                l if l.is_whitespace() => ' ',
                l if l.is_alphanumeric() => l,
                _ => continue,
            };
            // Two letters for one sound.
            let l = match (out.chars().next_back(), l) {
                (Some('c'), 'h') if out.ends_with("shc") => {
                    out.pop();
                    continue;
                }
                (Some('k'), 'h') => Some('h'),
                (Some('p'), 'h') => Some('f'),
                (Some('c'), 'k') => Some('k'),
                (Some('i'), 'e') => Some('e'),
                _ => None,
            }
            .inspect(|_| {
                out.pop();
            })
            .unwrap_or(l);
            if l == 'x' {
                out.push_str("ks");
            } else if !out.ends_with(l) {
                out.push(l);
            }
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// What is searched for in a list, in either alphabet.
pub struct Wanted {
    text: String,
    sound: String,
    cyrillic: bool,
}

impl Wanted {
    pub fn new(search: &str) -> Self {
        let text = search.trim().to_lowercase();
        Self { sound: sound(&text), cyrillic: text.chars().any(is_cyrillic), text }
    }

    /// Nothing is searched for, everything fits.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn is_in(&self, text: &str) -> bool {
        if self.is_empty() || text.to_lowercase().contains(&self.text) {
            return true;
        }
        // The sounds are compared only where there are two alphabets.
        (self.cyrillic || text.chars().any(is_cyrillic)) && self.sound.chars().count() > 1 && sound(text).contains(&self.sound)
    }
}
/// Whether both are one name.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (sound(a), sound(b));
    !a.is_empty() && a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_found_in_either_alphabet() {
        for (text, search) in [
            ("LOBODA", "лобода"),
            ("LOBODA", "Лобо"),
            ("Loboda", "ЛОБОДА "),
            ("MONATIK", "монатик"),
            ("Океан Ельзи", "okean elzy"),
            ("Dmitriy Bilan", "дмитрий"),
            ("Дмитрий Билан", "dmitry"),
            ("Max Korzh", "корж"),
            ("KALUSH", "калуш"),
            ("Михаил", "mikhail"),
            ("Щукин", "shchukin"),
            ("Твои глаза", "ГЛАЗА"),
            ("anything", " "),
        ] {
            assert!(Wanted::new(search).is_in(text), "{text} / {search}");
        }
        for (text, search) in [("LOBODA", "монатик"), ("Lights", "лобода"), ("LOBODA", "ь"), ("Karate", "carat"), ("Б", "а")] {
            assert!(!Wanted::new(search).is_in(text), "{text} / {search}");
        }
    }

    #[test]
    fn the_other_spelling_is_only_for_cyrillic() {
        assert_eq!(other("Лобода").as_deref(), Some("loboda"));
        assert_eq!(other("жадан і собаки 2").as_deref(), Some("zhadan i sobaki 2"));
        assert_eq!(other("loboda"), None);
        assert_eq!(other("ь"), None);
        assert!(same("LOBODA", "лобода") && !same("LOBODA x", "лобода") && !same("", "ь"));
    }
}
