//! Field disclosure for author profiles. Provisional fields have no value storage.
use serde::{Deserialize, Serialize};

pub const MAX_BIO_CHARS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Everyone,
    #[serde(rename = "self")]
    Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfilePolicies {
    pub pen_name: Visibility,
    pub avatar: Visibility,
    pub bio: Visibility,
    pub date_of_birth: Visibility,
    pub followers_list: Visibility,
    pub followers_count: Visibility,
    #[serde(default = "private")]
    pub following_list: Visibility,
    #[serde(default = "private")]
    pub following_count: Visibility,
}

fn private() -> Visibility {
    Visibility::Owner
}

impl Default for ProfilePolicies {
    fn default() -> Self {
        use Visibility::{Everyone, Owner};
        Self {
            pen_name: Everyone,
            avatar: Everyone,
            bio: Everyone,
            date_of_birth: Owner,
            followers_list: Everyone,
            followers_count: Everyone,
            following_list: Owner,
            following_count: Owner,
        }
    }
}

impl ProfilePolicies {
    /// Both fields must grant disclosure. A legacy mixed pair is private.
    pub fn following_visibility(self) -> Visibility {
        if self.following_list == Visibility::Everyone
            && self.following_count == Visibility::Everyone
        {
            Visibility::Everyone
        } else {
            Visibility::Owner
        }
    }

    pub fn normalized_following(self) -> Self {
        let visibility = self.following_visibility();
        Self {
            following_list: visibility,
            following_count: visibility,
            ..self
        }
    }

    /// A full snapshot is not consent to publish. Match a single explicit disclosure
    /// against the version checked by the store, including the legacy Following pair.
    pub fn permits_confirmed_change(
        self,
        next: Self,
        following_intent: Option<Visibility>,
        confirmed: Option<&str>,
    ) -> bool {
        use Visibility::{Everyone, Owner};
        let following = next.following_visibility();
        if next.following_list != next.following_count
            || following_intent.map_or(self.following_visibility() != following, |intent| {
                intent != following
            })
            || next.pen_name != Everyone
            || next.date_of_birth != Owner
            || (self.avatar, next.avatar) == (Owner, Everyone)
        {
            return false;
        }
        let mut opened = [
            ("bio", self.bio, next.bio),
            ("followers_list", self.followers_list, next.followers_list),
            (
                "followers_count",
                self.followers_count,
                next.followers_count,
            ),
        ]
        .into_iter()
        .filter_map(|(key, before, after)| ((before, after) == (Owner, Everyone)).then_some(key));
        opened.next() == confirmed
            && opened.next().is_none()
            && !(confirmed.is_some() && following_intent.is_some())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bio(String);

impl Bio {
    pub fn parse(raw: &str) -> Option<Self> {
        let value = raw.trim().replace("\r\n", "\n");
        let valid = value.chars().count() <= MAX_BIO_CHARS
            && !value.chars().any(|c| c.is_control() && c != '\n');
        valid.then_some(Self(value))
    }

    pub fn value(&self) -> Option<&str> {
        (!self.0.is_empty()).then_some(self.0.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclosure_requires_exactly_one_matching_field() {
        use Visibility::{Everyone, Owner};
        let initial = ProfilePolicies::default();
        let narrow = ProfilePolicies {
            bio: Owner,
            followers_list: Owner,
            ..initial
        };
        for (field, hidden) in [
            (
                "bio",
                ProfilePolicies {
                    bio: Owner,
                    ..initial
                },
            ),
            (
                "followers_list",
                ProfilePolicies {
                    followers_list: Owner,
                    ..initial
                },
            ),
            (
                "followers_count",
                ProfilePolicies {
                    followers_count: Owner,
                    ..initial
                },
            ),
        ] {
            assert!(initial.permits_confirmed_change(hidden, None, None));
            assert!(hidden.permits_confirmed_change(initial, None, Some(field)));
            assert!(!hidden.permits_confirmed_change(initial, None, None));
            assert!(!hidden.permits_confirmed_change(initial, None, Some("avatar")));
        }
        assert!(!narrow.permits_confirmed_change(initial, None, Some("bio")));
        assert!(!narrow.permits_confirmed_change(initial, None, Some("followers_list")));
        assert!(initial.permits_confirmed_change(narrow, None, None));
        assert!(!narrow.permits_confirmed_change(initial, None, None));
        assert!(!initial.permits_confirmed_change(
            ProfilePolicies {
                pen_name: Owner,
                ..initial
            },
            None,
            None
        ));
        assert!(!initial.permits_confirmed_change(
            ProfilePolicies {
                date_of_birth: Everyone,
                ..initial
            },
            None,
            None
        ));
    }

    #[test]
    fn following_requires_matching_intent_and_cannot_publish_another_field() {
        use Visibility::{Everyone, Owner};
        let private = ProfilePolicies {
            bio: Owner,
            ..ProfilePolicies::default()
        };
        let public = ProfilePolicies {
            following_list: Everyone,
            following_count: Everyone,
            ..private
        };
        for (before, after, intent) in [(private, public, Everyone), (public, private, Owner)] {
            assert!(before.permits_confirmed_change(after, Some(intent), None));
            assert!(!before.permits_confirmed_change(after, None, None));
            assert!(!before.permits_confirmed_change(
                ProfilePolicies {
                    bio: Everyone,
                    ..after
                },
                Some(intent),
                None
            ));
        }
        for mixed in [
            ProfilePolicies {
                following_list: Everyone,
                ..private
            },
            ProfilePolicies {
                following_count: Everyone,
                ..private
            },
        ] {
            assert_eq!(mixed.normalized_following(), private);
            assert!(mixed.permits_confirmed_change(private, None, None));
            assert!(!private.permits_confirmed_change(mixed, Some(Owner), None));
            assert!(!mixed.permits_confirmed_change(public, None, None));
        }
        let mut missing = serde_json::to_value(public).unwrap();
        missing.as_object_mut().unwrap().remove("following_count");
        let missing: ProfilePolicies = serde_json::from_value(missing).unwrap();
        assert_eq!(missing.normalized_following(), private);
        assert!(!public.permits_confirmed_change(missing, None, None));
    }

    #[test]
    fn bio_preserves_vietnamese_and_paragraphs() {
        assert_eq!(
            Bio::parse(" Gió\r\n\r\nMưa ").unwrap().value(),
            Some("Gió\n\nMưa")
        );
        assert_eq!(Bio::parse(" \n ").unwrap().value(), None);
        assert!(Bio::parse("mưa\0gió").is_none());
        assert!(Bio::parse(&"ế".repeat(MAX_BIO_CHARS + 1)).is_none());
    }
}
