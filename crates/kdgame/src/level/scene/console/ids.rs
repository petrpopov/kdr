//! Идентификаторы тел для консоли: `имя#номер`.
//!
//! {ВЫВ} Скрипты `.act` называют тело только его `sys_name` (`disappear(controller)`, `kill(...)`) и действуют на ВСЕХ тёзок разом или на первого по номеру; единственное, что различает двух `controller` на карте, — номер сущности (слот реестра, `{ДИЗ 0x515C40}`: «взять сущность по номеру»), он живёт, пока тело в реестре, и совпадает с тем, что печатает `pos`/диагностика выбора. Поэтому id = `sys_name#номер`: скриптовое имя плюс то, что делает его единственным.
use crate::level::scene::*;

/// Сколько тёзок называть в сообщении о неоднозначном имени.
const AMBIGUOUS_SHOWN: usize = 8;

impl GameScene {
    /// Id тела для вывода: `controller#12`.
    #[must_use]
    pub(in crate::level::scene) fn body_id(&self, number: usize) -> String {
        match self.try_body(number) {
            Some(body) => format!("{}#{number}", body.sys_name),
            None => format!("#{number}"),
        }
    }

    /// Живые тела (не выбывшие, не трупы) с этим `sys_name` по возрастанию номера.
    fn live_bodies_named(&self, sys_name: &str) -> Vec<usize> {
        self.bodies()
            .filter(|(_, body)| {
                body.sys_name.eq_ignore_ascii_case(sys_name)
                    && !body.is_gone()
                    && body.corpse.is_none()
            })
            .map(|(number, _)| number)
            .collect()
    }

    /// Слово консоли → номер тела. Формы: `controller#12`, `#12` или `12`, `controller` (если на карте такой один), `sel` (выбранный боец).
    /// Имя, которое носят несколько тел, не угадывается: ответ называет id всех тёзок.
    pub(in crate::level::scene) fn resolve_body(&self, word: &str) -> Result<usize, String> {
        let word = word.trim();
        if word.eq_ignore_ascii_case("sel") || word.eq_ignore_ascii_case("selected") {
            return self
                .world
                .selected
                .filter(|&number| self.try_body(number).is_some())
                .ok_or_else(|| "никто не выбран (sel)".to_owned());
        }
        let (name, digits) = match word.rsplit_once('#') {
            Some((name, digits)) => (name, Some(digits)),
            None if !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()) => {
                ("", Some(word))
            }
            None => (word, None),
        };
        if let Some(digits) = digits {
            let number: usize = digits.parse().map_err(|_| {
                format!("«{word}» — не id (ждали имя#номер, например controller#12)")
            })?;
            let body = self
                .try_body(number)
                .ok_or_else(|| Self::no_such_body(number))?;
            if !name.is_empty() && !body.sys_name.eq_ignore_ascii_case(name) {
                return Err(format!(
                    "под номером {number} стоит {}, а не «{name}»",
                    self.body_id(number)
                ));
            }
            return Ok(number);
        }
        let found = self.live_bodies_named(name);
        match found.as_slice() {
            [] => Err(format!("живого «{name}» на карте нет (all_npcs, team)")),
            [only] => Ok(*only),
            many => {
                let mut ids: Vec<String> = many
                    .iter()
                    .take(AMBIGUOUS_SHOWN)
                    .map(|&number| self.body_id(number))
                    .collect();
                if many.len() > AMBIGUOUS_SHOWN {
                    ids.push("...".to_owned());
                }
                Err(format!(
                    "«{name}» носят {} тел; укажите id: {}",
                    many.len(),
                    ids.join(", ")
                ))
            }
        }
    }

    /// Адресат команды с необязательным id: названный, иначе выбранный боец, иначе первый живой боец отряда ([`Self::cheat_target`]).
    pub(in crate::level::scene) fn target_or_default(
        &self,
        word: Option<&&str>,
    ) -> Result<usize, String> {
        match word {
            Some(word) => self.resolve_body(word),
            None => self
                .world
                .selected
                .filter(|&number| self.try_body(number).is_some())
                .or_else(|| self.cheat_target())
                .ok_or_else(|| "некому: не указан id и в отряде никого нет".to_owned()),
        }
    }
}
