use crate::settings::plain;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Genre {
    /// Jellyfin's ID, or several with commas when one genre has several spellings.
    pub id: String,
    pub name: String,
}

/// Other spellings and French names that metadata sources use, under one English name.
const SAME: &[(&str, &[&str])] = &[
    ("Adventure", &["Aventure"]),
    ("Comedy", &["Comédie"]),
    ("Documentary", &["Documentaire"]),
    ("Drama", &["Drame"]),
    ("Family", &["Familial"]),
    ("Fantasy", &["Fantastique"]),
    ("History", &["Histoire"]),
    ("Horror", &["Horreur"]),
    ("Music", &["Musique"]),
    ("Mystery", &["Mystère"]),
    ("Science Fiction", &["Sci-Fi", "SF"]),
    ("TV Movie", &["Téléfilm"]),
    ("War", &["Guerre"]),
];

/// Accents, capitals, spaces and hyphens don't make a different genre.
fn key(name: &str) -> String {
    plain(name).replace('&', "and").chars().filter(|c| c.is_alphanumeric()).collect()
}

/// One entry for each genre, however many ways the server spells it.
pub fn merge(genres: Vec<Genre>) -> Vec<Genre> {
    let mut merged: Vec<Genre> = Vec::new();
    for Genre { id, name } in genres {
        let wanted = key(&name);
        let shared = SAME.iter().find(|(one, others)| key(one) == wanted || others.iter().any(|other| key(other) == wanted)).map_or(name.as_str(), |(one, _)| one);
        match merged.iter_mut().find(|genre| key(&genre.name) == key(shared)) {
            Some(before) => before.id = format!("{},{id}", before.id),
            None => merged.push(Genre { id, name: shared.to_string() }),
        }
    }
    merged.sort_by_key(|genre| plain(&genre.name));
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(names: &[&str]) -> Vec<(String, String)> {
        merge(names.iter().enumerate().map(|(index, name)| Genre { id: index.to_string(), name: name.to_string() }).collect()).into_iter().map(|g| (g.id, g.name)).collect()
    }
    #[test]
    fn lists_a_genre_once_however_it_is_spelled() {
        assert_eq!(list(&["Science-Fiction", "sci-fi"]), [("0,1".into(), "Science Fiction".into())]);
        assert_eq!(list(&["Comédie", "Drama", "Comedy", "Drame"]), [("0,2".into(), "Comedy".into()), ("1,3".into(), "Drama".into())]);
    }
    #[test]
    fn leaves_different_genres_alone() {
        let names: Vec<_> = list(&["Sci-Fi & Fantasy", "Fantasy", "Action", "Action & Adventure"]).into_iter().map(|(_, name)| name).collect();
        assert_eq!(names, ["Action", "Action & Adventure", "Fantasy", "Sci-Fi & Fantasy"]);
    }
}
