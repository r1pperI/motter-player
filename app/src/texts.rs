//! Every text of the program in its six languages, and numbers, times and dates in words.

use motter_core::catalog::{AlbumType, Day, Kind};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    Ukrainian,
    English,
    Russian,
    Polish,
    German,
    Spanish,
}

impl Language {
    pub const ALL: [Self; 6] = [Self::Ukrainian, Self::English, Self::Russian, Self::Polish, Self::German, Self::Spanish];

    pub fn name(self) -> &'static str {
        ["Українська", "English", "Русский", "Polski", "Deutsch", "Español"][self as usize]
    }

    /// From a name such as `uk-UA`.
    pub fn of_locale(locale: &str) -> Self {
        match locale.get(..2).unwrap_or_default().to_ascii_lowercase().as_str() {
            "uk" => Self::Ukrainian,
            "ru" | "be" => Self::Russian,
            "pl" => Self::Polish,
            "de" => Self::German,
            "es" => Self::Spanish,
            _ => Self::English,
        }
    }
}

static NOW: AtomicU8 = AtomicU8::new(1);

pub fn set_language(l: Language) {
    NOW.store(l as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    Language::ALL[usize::from(NOW.load(Ordering::Relaxed)).min(5)]
}

pub fn t(text: T) -> &'static str {
    text.all()[language() as usize]
}

/// Puts a name in the place of `{}`.
pub fn fill(text: T, name: &str) -> String {
    t(text).replace("{}", name)
}

macro_rules! texts {
    ($($name:ident: $uk:literal, $en:literal, $ru:literal, $pl:literal, $de:literal, $es:literal;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum T { $($name),+ }

        impl T {
            #[cfg(test)]
            const ALL: &'static [T] = &[$(T::$name),+];

            fn all(self) -> &'static [&'static str; 6] {
                match self { $(T::$name => &[$uk, $en, $ru, $pl, $de, $es]),+ }
            }
        }
    };
}

texts! {
    Home: "Головна", "Home", "Главная", "Główna", "Startseite", "Inicio";
    Library: "Бібліотека", "Library", "Библиотека", "Biblioteka", "Bibliothek", "Biblioteca";
    LikedSongs: "Улюблені пісні", "Liked Songs", "Любимые песни", "Polubione utwory", "Lieblingssongs", "Canciones que te gustan";
    LocalFiles: "Мої файли", "Local files", "Мои файлы", "Moje pliki", "Eigene Dateien", "Archivos locales";
    Playlists: "Плейлисти", "Playlists", "Плейлисты", "Playlisty", "Playlists", "Listas";
    Albums: "Альбоми", "Albums", "Альбомы", "Albumy", "Alben", "Álbumes";
    Artists: "Виконавці", "Artists", "Исполнители", "Wykonawcy", "Künstler", "Artistas";
    Podcasts: "Подкасти", "Podcasts", "Подкасты", "Podcasty", "Podcasts", "Pódcasts";
    Audiobooks: "Аудіокниги", "Audiobooks", "Аудиокниги", "Audiobooki", "Hörbücher", "Audiolibros";
    Episodes: "Епізоди", "Episodes", "Выпуски", "Odcinki", "Folgen", "Episodios";
    Chapters: "Розділи", "Chapters", "Главы", "Rozdziały", "Kapitel", "Capítulos";
    Songs: "Пісні", "Songs", "Песни", "Utwory", "Songs", "Canciones";
    Profiles: "Профілі", "Profiles", "Профили", "Profile", "Profile", "Perfiles";
    Authors: "Автори", "Authors", "Авторы", "Autorzy", "Autoren", "Autores";
    Singles: "Сингли та EP", "Singles and EPs", "Синглы и EP", "Single i EP-ki", "Singles und EPs", "Sencillos y EP";
    Compilations: "Збірки", "Compilations", "Сборники", "Składanki", "Sammlungen", "Recopilaciones";
    Song: "Пісня", "Song", "Песня", "Utwór", "Song", "Canción";
    Album: "Альбом", "Album", "Альбом", "Album", "Album", "Álbum";
    Artist: "Виконавець", "Artist", "Исполнитель", "Wykonawca", "Künstler", "Artista";
    Playlist: "Плейлист", "Playlist", "Плейлист", "Playlista", "Playlist", "Lista";
    Folder: "Папка", "Folder", "Папка", "Folder", "Ordner", "Carpeta";
    Podcast: "Подкаст", "Podcast", "Подкаст", "Podcast", "Podcast", "Pódcast";
    Audiobook: "Аудіокнига", "Audiobook", "Аудиокнига", "Audiobook", "Hörbuch", "Audiolibro";
    Episode: "Епізод", "Episode", "Выпуск", "Odcinek", "Folge", "Episodio";
    Profile: "Профіль", "Profile", "Профиль", "Profil", "Profil", "Perfil";
    Genre: "Жанр", "Genre", "Жанр", "Gatunek", "Genre", "Género";
    Author: "Автор", "Author", "Автор", "Autor", "Autor", "Autor";
    Single: "Сингл", "Single", "Сингл", "Singiel", "Single", "Sencillo";
    Compilation: "Збірка", "Compilation", "Сборник", "Składanka", "Sammlung", "Recopilación";
    Title: "Назва", "Title", "Название", "Tytuł", "Titel", "Título";
    Plays: "Прослухування", "Plays", "Прослушивания", "Odtworzenia", "Wiedergaben", "Reproducciones";
    Added: "Додано", "Added", "Добавлено", "Dodano", "Hinzugefügt", "Añadido";
    Time: "Час", "Time", "Время", "Czas", "Länge", "Duración";
    Sound: "Звук", "Sound", "Звук", "Dźwięk", "Klang", "Sonido";
    All: "Усе", "All", "Всё", "Wszystko", "Alles", "Todo";
    Play: "Слухати", "Play", "Слушать", "Odtwórz", "Abspielen", "Reproducir";
    Pause: "Пауза", "Pause", "Пауза", "Pauza", "Pause", "Pausa";
    Listen: "Слухати", "Listen", "Слушать", "Słuchaj", "Anhören", "Escuchar";
    Next: "Далі", "Next", "Дальше", "Następny", "Weiter", "Siguiente";
    Previous: "Назад", "Previous", "Назад", "Poprzedni", "Zurück", "Anterior";
    Shuffle: "Перемішати", "Shuffle", "Перемешать", "Losowo", "Zufällig", "Aleatorio";
    Repeat: "Повтор", "Repeat", "Повтор", "Powtarzanie", "Wiederholen", "Repetir";
    RepeatOff: "Без повтору", "No repeat", "Без повтора", "Bez powtarzania", "Nicht wiederholen", "Sin repetir";
    RepeatAll: "Повторювати все", "Repeat all", "Повторять всё", "Powtarzaj wszystko", "Alles wiederholen", "Repetir todo";
    RepeatOne: "Повторювати пісню", "Repeat song", "Повторять песню", "Powtarzaj utwór", "Song wiederholen", "Repetir canción";
    RepeatFromHere: "Повторювати звідси", "Repeat from here", "Повторять отсюда", "Powtarzaj stąd", "Ab hier wiederholen", "Repetir desde aquí";
    RepeatToHere: "Повторювати досюди", "Repeat up to here", "Повторять досюда", "Powtarzaj dotąd", "Bis hier wiederholen", "Repetir hasta aquí";
    RepeatPartOff: "Не повторювати уривок", "Stop repeating this part", "Не повторять отрывок", "Nie powtarzaj fragmentu", "Teil nicht wiederholen", "No repetir este fragmento";
    Volume: "Гучність", "Volume", "Громкость", "Głośność", "Lautstärke", "Volumen";
    Mute: "Вимкнути звук", "Mute", "Выключить звук", "Wycisz", "Stumm", "Silenciar";
    Unmute: "Увімкнути звук", "Unmute", "Включить звук", "Włącz dźwięk", "Ton an", "Activar sonido";
    Queue: "Черга", "Queue", "Очередь", "Kolejka", "Schlange", "Cola";
    Lyrics: "Текст", "Lyrics", "Текст", "Tekst", "Songtext", "Letra";
    Details: "Деталі", "Details", "Детали", "Szczegóły", "Details", "Detalles";
    Devices: "Пристрої", "Devices", "Устройства", "Urządzenia", "Geräte", "Dispositivos";
    Expand: "Розгорнути", "Expand", "Развернуть", "Rozwiń", "Vergrößern", "Ampliar";
    MiniPlayer: "Мініпрогравач", "Mini player", "Мини-плеер", "Miniodtwarzacz", "Mini-Player", "Minirreproductor";
    FullScreen: "На весь екран", "Full screen", "На весь экран", "Pełny ekran", "Vollbild", "Pantalla completa";
    More: "Більше", "More", "Ещё", "Więcej", "Mehr", "Más";
    Close: "Закрити", "Close", "Закрыть", "Zamknij", "Schließen", "Cerrar";
    Cancel: "Скасувати", "Cancel", "Отмена", "Anuluj", "Abbrechen", "Cancelar";
    Save: "Зберегти", "Save", "Сохранить", "Zapisz", "Speichern", "Guardar";
    Create: "Створити", "Create", "Создать", "Utwórz", "Erstellen", "Crear";
    Delete: "Видалити", "Delete", "Удалить", "Usuń", "Löschen", "Eliminar";
    Remove: "Прибрати", "Remove", "Убрать", "Usuń", "Entfernen", "Quitar";
    Rename: "Перейменувати", "Rename", "Переименовать", "Zmień nazwę", "Umbenennen", "Cambiar nombre";
    Open: "Відкрити", "Open", "Открыть", "Otwórz", "Öffnen", "Abrir";
    Clear: "Очистити", "Clear", "Очистить", "Wyczyść", "Leeren", "Borrar";
    Change: "Змінити", "Change", "Изменить", "Zmień", "Ändern", "Cambiar";
    Refresh: "Оновити", "Refresh", "Обновить", "Odśwież", "Aktualisieren", "Actualizar";
    Update: "Оновити", "Update", "Обновить", "Aktualizuj", "Aktualisieren", "Actualizar";
    Updates: "Оновлення", "Updates", "Обновления", "Aktualizacje", "Updates", "Actualizaciones";
    NewVersion: "Є нова версія {}", "Version {} is out", "Вышла версия {}", "Jest nowa wersja {}", "Version {} ist da", "Ya está la versión {}";
    Install: "Встановити", "Install", "Установить", "Zainstaluj", "Installieren", "Instalar";
    Restart: "Перезапустити", "Restart", "Перезапустить", "Uruchom ponownie", "Neu starten", "Reiniciar";
    Continue: "Продовжити", "Continue", "Продолжить", "Dalej", "Weiter", "Continuar";
    TryAgain: "Спробувати ще раз", "Try again", "Попробовать ещё раз", "Spróbuj ponownie", "Erneut versuchen", "Reintentar";
    CheckAgain: "Перевірити знову", "Check again", "Проверить снова", "Sprawdź ponownie", "Erneut prüfen", "Comprobar de nuevo";
    TurnOff: "Вимкнути", "Turn off", "Выключить", "Wyłącz", "Ausschalten", "Desactivar";
    Off: "Вимкнено", "Off", "Выключено", "Wyłączone", "Aus", "Desactivado";
    Back: "Назад", "Back", "Назад", "Wstecz", "Zurück", "Atrás";
    Forward: "Вперед", "Forward", "Вперёд", "Dalej", "Vorwärts", "Adelante";
    Sort: "Сортування", "Sort", "Сортировка", "Sortowanie", "Sortieren", "Ordenar";
    ViewAs: "Вигляд", "View", "Вид", "Widok", "Ansicht", "Vista";
    Name: "Назва", "Name", "Название", "Nazwa", "Name", "Nombre";
    Description: "Опис", "Description", "Описание", "Opis", "Beschreibung", "Descripción";
    Search: "Пошук", "Search", "Поиск", "Szukaj", "Suche", "Buscar";
    WhatToPlay: "Що хочете послухати?", "What do you want to play?", "Что хотите послушать?", "Czego chcesz posłuchać?", "Was möchtest du hören?", "¿Qué quieres escuchar?";
    FindSongs: "Знайти пісні", "Find songs", "Найти песни", "Znajdź utwory", "Songs finden", "Buscar canciones";
    SearchHere: "Шукати тут", "Search here", "Искать здесь", "Szukaj tutaj", "Hier suchen", "Buscar aquí";
    RecentSearches: "Нещодавні пошуки", "Recent searches", "Недавние поиски", "Ostatnie wyszukiwania", "Letzte Suchen", "Búsquedas recientes";
    SearchStart: "Знайдіть свою музику", "Find your music", "Найдите свою музыку", "Znajdź swoją muzykę", "Finde deine Musik", "Encuentra tu música";
    SearchStartWhy: "Введіть назву пісні, виконавця або альбому. Посилання Spotify теж підійде.", "Type a song, an artist or an album. A Spotify link works too.", "Введите название песни, исполнителя или альбома. Ссылка Spotify тоже подойдёт.", "Wpisz utwór, wykonawcę lub album. Link Spotify też zadziała.", "Gib einen Song, Künstler oder ein Album ein. Ein Spotify-Link geht auch.", "Escribe una canción, un artista o un álbum. También sirve un enlace de Spotify.";
    SearchFor: "Пошук: {}", "Search: {}", "Поиск: {}", "Szukaj: {}", "Suche: {}", "Búsqueda: {}";
    BestMatch: "Найкращий збіг", "Best match", "Лучшее совпадение", "Najlepszy wynik", "Bester Treffer", "Mejor resultado";
    NothingFound: "Нічого не знайдено", "Nothing found", "Ничего не найдено", "Nic nie znaleziono", "Nichts gefunden", "No se ha encontrado nada";
    NothingFor: "За запитом «{}» нічого немає. Перевірте написання.", "There is nothing for “{}”. Check the spelling.", "По запросу «{}» ничего нет. Проверьте написание.", "Brak wyników dla „{}”. Sprawdź pisownię.", "Für „{}“ gibt es nichts. Prüfe die Schreibweise.", "No hay nada para «{}». Revisa la ortografía.";
    Browse: "Огляд", "Browse", "Обзор", "Przeglądaj", "Stöbern", "Explorar";
    MixOfTheDay: "Мікс дня", "Mix of the day", "Микс дня", "Miks dnia", "Mix des Tages", "Mix del día";
    ForYou: "Для вас", "For you", "Для вас", "Dla ciebie", "Für dich", "Para ti";
    RecentlyPlayed: "Нещодавно слухали", "Recently played", "Недавно слушали", "Ostatnio odtwarzane", "Zuletzt gehört", "Escuchado recientemente";
    SeeAll: "Показати все", "See all", "Показать все", "Pokaż wszystko", "Alle anzeigen", "Ver todo";
    Recents: "Нещодавнє", "Recents", "Недавнее", "Ostatnie", "Verlauf", "Recientes";
    RecentsEmpty: "Тут з’явиться те, що ви слухали.", "What you listened to will appear here.", "Здесь появится то, что вы слушали.", "Tu pojawi się to, czego słuchasz.", "Hier erscheint, was du gehört hast.", "Aquí aparecerá lo que hayas escuchado.";
    NothingHere: "Тут поки порожньо", "Nothing here yet", "Здесь пока пусто", "Na razie pusto", "Noch nichts hier", "Aún no hay nada";
    Today: "Сьогодні", "Today", "Сегодня", "Dzisiaj", "Heute", "Hoy";
    Yesterday: "Учора", "Yesterday", "Вчера", "Wczoraj", "Gestern", "Ayer";
    CantLoad: "Не вдалося завантажити", "Could not load this", "Не удалось загрузить", "Nie udało się wczytać", "Konnte nicht geladen werden", "No se ha podido cargar";
    CantLoadWhy: "Перевірте інтернет і спробуйте ще раз.", "Check your connection and try again.", "Проверьте интернет и попробуйте ещё раз.", "Sprawdź połączenie i spróbuj ponownie.", "Prüfe deine Verbindung und versuche es erneut.", "Comprueba tu conexión e inténtalo de nuevo.";
    CantPlay: "Не вдалося відтворити.", "Could not play this.", "Не удалось включить.", "Nie udało się odtworzyć.", "Konnte nicht abgespielt werden.", "No se ha podido reproducir.";
    DidNotWork: "Не вийшло. Спробуйте ще раз.", "That did not work. Try again.", "Не получилось. Попробуйте ещё раз.", "Nie udało się. Spróbuj ponownie.", "Das hat nicht geklappt. Versuche es erneut.", "No ha funcionado. Inténtalo de nuevo.";
    CustomOrder: "Свій порядок", "Custom order", "Свой порядок", "Własna kolejność", "Eigene Reihenfolge", "Orden propio";
    OrderRecent: "Нещодавні", "Recent", "Недавние", "Ostatnie", "Zuletzt verwendet", "Recientes";
    OrderAdded: "Дата додавання", "Date added", "Дата добавления", "Data dodania", "Hinzugefügt am", "Fecha de adición";
    OrderName: "За назвою", "Name", "По названию", "Nazwa", "Name", "Nombre";
    OrderCreator: "За автором", "Creator", "По автору", "Twórca", "Ersteller", "Creador";
    NoLikes: "Ще немає улюблених пісень", "No liked songs yet", "Пока нет любимых песен", "Brak polubionych utworów", "Noch keine Lieblingssongs", "Aún no hay canciones favoritas";
    NoLikesWhy: "Натисніть на серце біля пісні, і вона з’явиться тут.", "Press the heart next to a song and it will appear here.", "Нажмите на сердце рядом с песней, и она появится здесь.", "Naciśnij serce obok utworu, a pojawi się tutaj.", "Klicke auf das Herz neben einem Song, dann erscheint er hier.", "Pulsa el corazón junto a una canción y aparecerá aquí.";
    EmptyPlaylist: "У плейлисті ще немає пісень", "This playlist is empty", "В плейлисте пока нет песен", "Ta playlista jest pusta", "Diese Playlist ist leer", "Esta lista está vacía";
    EmptyPlaylistWhy: "Знайдіть пісню та додайте її через меню «…».", "Find a song and add it from its “…” menu.", "Найдите песню и добавьте её через меню «…».", "Znajdź utwór i dodaj go z menu „…”.", "Finde einen Song und füge ihn über das Menü „…“ hinzu.", "Busca una canción y añádela desde el menú «…».";
    EmptyLibrary: "Бібліотека порожня", "Your library is empty", "Библиотека пуста", "Biblioteka jest pusta", "Deine Bibliothek ist leer", "Tu biblioteca está vacía";
    EmptyLibraryWhy: "Додавайте альбоми, плейлисти та виконавців, які вам подобаються.", "Add albums, playlists and artists you like.", "Добавляйте альбомы, плейлисты и исполнителей, которые вам нравятся.", "Dodawaj albumy, playlisty i wykonawców, których lubisz.", "Füge Alben, Playlists und Künstler hinzu, die du magst.", "Añade álbumes, listas y artistas que te gusten.";
    EmptyFolder: "Папка порожня", "This folder is empty", "Папка пуста", "Folder jest pusty", "Dieser Ordner ist leer", "La carpeta está vacía";
    EmptyFolderWhy: "Перемістіть сюди плейлист через його меню.", "Move a playlist here from its menu.", "Переместите сюда плейлист через его меню.", "Przenieś tu playlistę z jej menu.", "Verschiebe eine Playlist über ihr Menü hierher.", "Mueve aquí una lista desde su menú.";
    Popular: "Популярне", "Popular", "Популярное", "Popularne", "Beliebt", "Popular";
    Featuring: "За участю", "Featuring", "С участием", "Z udziałem", "Mit dabei", "Con la participación de";
    About: "Про виконавця", "About", "Об исполнителе", "Informacje", "Über", "Acerca de";
    AboutArtist: "Про виконавця", "About the artist", "Об исполнителе", "O wykonawcy", "Über den Künstler", "Sobre el artista";
    Follow: "Стежити", "Follow", "Подписаться", "Obserwuj", "Folgen", "Seguir";
    Following: "Ви стежите", "Following", "Вы подписаны", "Obserwujesz", "Gefolgt", "Siguiendo";
    Unfollow: "Не стежити", "Unfollow", "Отписаться", "Przestań obserwować", "Nicht mehr folgen", "Dejar de seguir";
    AddToLiked: "Додати до улюблених", "Add to Liked Songs", "Добавить в любимые", "Dodaj do polubionych", "Zu Lieblingssongs hinzufügen", "Añadir a favoritas";
    RemoveFromLiked: "Прибрати з улюблених", "Remove from Liked Songs", "Убрать из любимых", "Usuń z polubionych", "Aus Lieblingssongs entfernen", "Quitar de favoritas";
    AddToLibrary: "Додати до бібліотеки", "Add to library", "Добавить в библиотеку", "Dodaj do biblioteki", "Zur Bibliothek hinzufügen", "Añadir a la biblioteca";
    RemoveFromLibrary: "Прибрати з бібліотеки", "Remove from library", "Убрать из библиотеки", "Usuń z biblioteki", "Aus Bibliothek entfernen", "Quitar de la biblioteca";
    AddToPlaylist: "Додати до плейлиста", "Add to playlist", "Добавить в плейлист", "Dodaj do playlisty", "Zu Playlist hinzufügen", "Añadir a una lista";
    RemoveFromPlaylist: "Прибрати з плейлиста", "Remove from playlist", "Убрать из плейлиста", "Usuń z playlisty", "Aus Playlist entfernen", "Quitar de la lista";
    AddToQueue: "Додати до черги", "Add to queue", "Добавить в очередь", "Dodaj do kolejki", "Zur Schlange hinzufügen", "Añadir a la cola";
    PlayNext: "Відтворити наступною", "Play next", "Включить следующей", "Odtwórz następnie", "Als Nächstes spielen", "Reproducir a continuación";
    AddedToLiked: "Додано до улюблених", "Added to Liked Songs", "Добавлено в любимые", "Dodano do polubionych", "Zu Lieblingssongs hinzugefügt", "Añadida a favoritas";
    RemovedFromLiked: "Прибрано з улюблених", "Removed from Liked Songs", "Убрано из любимых", "Usunięto z polubionych", "Aus Lieblingssongs entfernt", "Quitada de favoritas";
    AddedToLibrary: "Додано до бібліотеки", "Added to library", "Добавлено в библиотеку", "Dodano do biblioteki", "Zur Bibliothek hinzugefügt", "Añadido a la biblioteca";
    RemovedFromLibrary: "Прибрано з бібліотеки", "Removed from library", "Убрано из библиотеки", "Usunięto z biblioteki", "Aus Bibliothek entfernt", "Quitado de la biblioteca";
    AddedToPlaylist: "Додано до плейлиста", "Added to playlist", "Добавлено в плейлист", "Dodano do playlisty", "Zur Playlist hinzugefügt", "Añadida a la lista";
    RemovedFromPlaylist: "Прибрано з плейлиста", "Removed from playlist", "Убрано из плейлиста", "Usunięto z playlisty", "Aus Playlist entfernt", "Quitada de la lista";
    AddedToQueue: "Додано до черги", "Added to queue", "Добавлено в очередь", "Dodano do kolejki", "Zur Schlange hinzugefügt", "Añadida a la cola";
    PlaylistCreated: "Плейлист створено", "Playlist created", "Плейлист создан", "Utworzono playlistę", "Playlist erstellt", "Lista creada";
    FolderCreated: "Папку створено", "Folder created", "Папка создана", "Utworzono folder", "Ordner erstellt", "Carpeta creada";
    Saved: "Збережено", "Saved", "Сохранено", "Zapisano", "Gespeichert", "Guardado";
    Removed: "Видалено", "Deleted", "Удалено", "Usunięto", "Gelöscht", "Eliminado";
    Cleared: "Очищено", "Cleared", "Очищено", "Wyczyszczono", "Geleert", "Borrado";
    Copied: "Скопійовано", "Copied", "Скопировано", "Skopiowano", "Kopiert", "Copiado";
    CopyLink: "Копіювати посилання", "Copy link", "Скопировать ссылку", "Kopiuj link", "Link kopieren", "Copiar enlace";
    Pin: "Закріпити", "Pin", "Закрепить", "Przypnij", "Anheften", "Fijar";
    Unpin: "Відкріпити", "Unpin", "Открепить", "Odepnij", "Lösen", "Dejar de fijar";
    Pinned: "Закріплено", "Pinned", "Закреплено", "Przypięto", "Angeheftet", "Fijado";
    Unpinned: "Відкріплено", "Unpinned", "Откреплено", "Odpięto", "Gelöst", "Ya no está fijado";
    NewPlaylist: "Новий плейлист", "New playlist", "Новый плейлист", "Nowa playlista", "Neue Playlist", "Nueva lista";
    NewFolder: "Нова папка", "New folder", "Новая папка", "Nowy folder", "Neuer Ordner", "Nueva carpeta";
    EditDetails: "Змінити назву й опис", "Edit details", "Изменить название и описание", "Edytuj szczegóły", "Details bearbeiten", "Editar detalles";
    MoveToFolder: "Перемістити до папки", "Move to folder", "Переместить в папку", "Przenieś do folderu", "In Ordner verschieben", "Mover a una carpeta";
    NoFolder: "Без папки", "No folder", "Без папки", "Bez folderu", "Kein Ordner", "Sin carpeta";
    DeletePlaylistAsk: "Видалити плейлист «{}»?", "Delete the playlist “{}”?", "Удалить плейлист «{}»?", "Usunąć playlistę „{}”?", "Playlist „{}“ löschen?", "¿Eliminar la lista «{}»?";
    DeleteFolderAsk: "Видалити папку «{}»? Плейлисти з неї залишаться.", "Delete the folder “{}”? Its playlists stay.", "Удалить папку «{}»? Плейлисты из неё останутся.", "Usunąć folder „{}”? Playlisty zostaną.", "Ordner „{}“ löschen? Die Playlists bleiben.", "¿Eliminar la carpeta «{}»? Sus listas se conservan.";
    MoveUp: "Вище", "Move up", "Выше", "Przenieś wyżej", "Nach oben", "Subir";
    MoveDown: "Нижче", "Move down", "Ниже", "Przenieś niżej", "Nach unten", "Bajar";
    MoveToTop: "На початок", "Move to top", "В начало", "Na początek", "Ganz nach oben", "Mover al principio";
    MoveToBottom: "У кінець", "Move to bottom", "В конец", "Na koniec", "Ganz nach unten", "Mover al final";
    SleepTimer: "Таймер сну", "Sleep timer", "Таймер сна", "Wyłącznik czasowy", "Schlaftimer", "Temporizador";
    SleepSet: "Таймер увімкнено", "Sleep timer is on", "Таймер включён", "Wyłącznik włączony", "Schlaftimer ist an", "Temporizador activado";
    SleepOff: "Таймер вимкнено", "Sleep timer is off", "Таймер выключен", "Wyłącznik wyłączony", "Schlaftimer ist aus", "Temporizador desactivado";
    EndOfTrack: "У кінці пісні", "End of the song", "В конце песни", "Na końcu utworu", "Am Ende des Songs", "Al final de la canción";
    Radio: "радіо", "radio", "радио", "radio", "Radio", "radio";
    GoToRadio: "Радіо за піснею", "Go to track radio", "Радио по песне", "Radio utworu", "Song-Radio", "Radio de la canción";
    GoToArtist: "До виконавця", "Go to artist", "К исполнителю", "Przejdź do wykonawcy", "Zum Künstler", "Ir al artista";
    GoToAlbum: "До альбому", "Go to album", "К альбому", "Przejdź do albumu", "Zum Album", "Ir al álbum";
    GoToShow: "До подкасту", "Go to podcast", "К подкасту", "Przejdź do podcastu", "Zum Podcast", "Ir al pódcast";
    Credits: "Автори пісні", "View credits", "Авторы песни", "Twórcy utworu", "Mitwirkende", "Ver créditos";
    ThisSong: "Ця пісня", "This song", "Эта песня", "Ten utwór", "Dieser Song", "Esta canción";
    NowPlaying: "Зараз грає", "Now playing", "Сейчас играет", "Teraz odtwarzane", "Jetzt läuft", "Sonando ahora";
    NextInQueue: "Далі в черзі", "Next in queue", "Дальше в очереди", "Następne w kolejce", "Als Nächstes in der Schlange", "Siguiente en la cola";
    NextUp: "Далі", "Next up", "Дальше", "Następnie", "Als Nächstes", "A continuación";
    NextFrom: "Далі: {}", "Next from: {}", "Дальше: {}", "Następnie z: {}", "Als Nächstes aus: {}", "A continuación de: {}";
    QueueEmpty: "Нічого не грає", "Nothing is playing", "Ничего не играет", "Nic nie gra", "Es läuft nichts", "No suena nada";
    QueueEmptyWhy: "Увімкніть пісню, і тут з’явиться черга.", "Play a song and the queue will appear here.", "Включите песню, и здесь появится очередь.", "Włącz utwór, a pojawi się tu kolejka.", "Spiele einen Song, dann erscheint hier die Schlange.", "Pon una canción y aquí aparecerá la cola.";
    NoLyrics: "Тексту немає", "No lyrics", "Текста нет", "Brak tekstu", "Kein Songtext", "Sin letra";
    NoLyricsWhy: "Для цієї пісні текст не знайдено.", "No lyrics were found for this song.", "Для этой песни текст не найден.", "Nie znaleziono tekstu tego utworu.", "Für diesen Song wurde kein Text gefunden.", "No se ha encontrado la letra de esta canción.";
    NoFolders: "Слухайте свої файли", "Play your own files", "Слушайте свои файлы", "Słuchaj własnych plików", "Spiele deine eigenen Dateien", "Escucha tus archivos";
    NoFoldersWhy: "Додайте папку з музикою або перетягніть її у вікно. Підходять MP3, M4A, AAC, FLAC, Ogg і WAV.", "Add a folder with music or drop it on the window. MP3, M4A, AAC, FLAC, Ogg and WAV work.", "Добавьте папку с музыкой или перетащите её в окно. Подходят MP3, M4A, AAC, FLAC, Ogg и WAV.", "Dodaj folder z muzyką lub upuść go na okno. Działają MP3, M4A, AAC, FLAC, Ogg i WAV.", "Füge einen Musikordner hinzu oder zieh ihn ins Fenster. MP3, M4A, AAC, FLAC, Ogg und WAV gehen.", "Añade una carpeta con música o suéltala en la ventana. Sirven MP3, M4A, AAC, FLAC, Ogg y WAV.";
    NoMusicInFolders: "У ваших папках немає музики.", "There is no music in your folders.", "В ваших папках нет музыки.", "W twoich folderach nie ma muzyki.", "In deinen Ordnern ist keine Musik.", "No hay música en tus carpetas.";
    AddFolder: "Додати папку", "Add folder", "Добавить папку", "Dodaj folder", "Ordner hinzufügen", "Añadir carpeta";
    MusicFolders: "Папки з музикою", "Music folders", "Папки с музыкой", "Foldery z muzyką", "Musikordner", "Carpetas de música";
    DropHere: "Відпустіть, щоб додати музику", "Drop to add music", "Отпустите, чтобы добавить музыку", "Upuść, aby dodać muzykę", "Loslassen, um Musik hinzuzufügen", "Suelta para añadir música";
    Account: "Акаунт", "Account", "Аккаунт", "Konto", "Konto", "Cuenta";
    Settings: "Налаштування", "Settings", "Настройки", "Ustawienia", "Einstellungen", "Ajustes";
    SignIn: "Увійти", "Sign in", "Войти", "Zaloguj się", "Anmelden", "Iniciar sesión";
    SignOut: "Вийти", "Sign out", "Выйти", "Wyloguj się", "Abmelden", "Cerrar sesión";
    SignOutAsk: "Вийти з акаунта Spotify на цьому комп’ютері?", "Sign out of Spotify on this computer?", "Выйти из аккаунта Spotify на этом компьютере?", "Wylogować się ze Spotify na tym komputerze?", "Auf diesem Computer von Spotify abmelden?", "¿Cerrar la sesión de Spotify en este ordenador?";
    ChooseLanguage: "Оберіть мову", "Choose your language", "Выберите язык", "Wybierz język", "Wähle deine Sprache", "Elige tu idioma";
    LanguageName: "Мова", "Language", "Язык", "Język", "Sprache", "Idioma";
    SignInTitle: "Увійдіть у Spotify", "Sign in to Spotify", "Войдите в Spotify", "Zaloguj się do Spotify", "Bei Spotify anmelden", "Inicia sesión en Spotify";
    SignInWhy: "Вхід відбувається на сторінці Spotify. Пароль ця програма не бачить.", "You sign in on Spotify’s own page. This program never sees your password.", "Вход происходит на странице Spotify. Пароль эта программа не видит.", "Logujesz się na stronie Spotify. Ten program nie widzi twojego hasła.", "Du meldest dich auf der Seite von Spotify an. Dieses Programm sieht dein Passwort nie.", "Inicias sesión en la página de Spotify. Este programa nunca ve tu contraseña.";
    SignInFailed: "Увійти не вдалося.", "Signing in did not work.", "Войти не удалось.", "Logowanie nie powiodło się.", "Die Anmeldung hat nicht geklappt.", "No se ha podido iniciar sesión.";
    CodeHow: "Відкрийте сторінку Spotify і перевірте, що код там такий самий.", "Open Spotify’s page and check that it shows the same code.", "Откройте страницу Spotify и проверьте, что код там такой же.", "Otwórz stronę Spotify i sprawdź, czy kod jest taki sam.", "Öffne die Seite von Spotify und prüfe, ob dort derselbe Code steht.", "Abre la página de Spotify y comprueba que muestra el mismo código.";
    OpenPage: "Відкрити сторінку", "Open page", "Открыть страницу", "Otwórz stronę", "Seite öffnen", "Abrir página";
    CopyCode: "Копіювати код", "Copy code", "Скопировать код", "Kopiuj kod", "Code kopieren", "Copiar código";
    WaitingForYou: "Чекаємо на підтвердження", "Waiting for you to confirm", "Ждём подтверждения", "Czekamy na potwierdzenie", "Warten auf Bestätigung", "Esperando tu confirmación";
    WithoutAccount: "Слухати лише свої файли", "Only play my own files", "Слушать только свои файлы", "Słuchaj tylko własnych plików", "Nur eigene Dateien spielen", "Escuchar solo mis archivos";
    NeedsPremium: "Для музики Spotify потрібен Premium", "Music from Spotify needs Premium", "Для музыки Spotify нужен Premium", "Muzyka ze Spotify wymaga Premium", "Musik von Spotify braucht Premium", "La música de Spotify necesita Premium";
    NeedsPremiumWhy: "Так вирішив Spotify, і програма це не обходить. Бібліотеку можна переглядати, а свої файли слухати.", "That is Spotify’s rule and the program does not go around it. You can look through your library and play your own files.", "Так решил Spotify, и программа это не обходит. Библиотеку можно смотреть, а свои файлы слушать.", "To zasada Spotify i program jej nie omija. Możesz przeglądać bibliotekę i słuchać własnych plików.", "Das ist die Regel von Spotify, und das Programm umgeht sie nicht. Du kannst deine Bibliothek ansehen und eigene Dateien spielen.", "Es la norma de Spotify y el programa no la elude. Puedes ver tu biblioteca y escuchar tus archivos.";
    PlayMyFiles: "Слухати свої файли", "Play my files", "Слушать свои файлы", "Słuchaj moich plików", "Meine Dateien spielen", "Escuchar mis archivos";
    SoloistHead: "Програвач Spotify", "Spotify’s player", "Плеер Spotify", "Odtwarzacz Spotify", "Player von Spotify", "Reproductor de Spotify";
    SoloistTitle: "Три кроки до музики", "Three steps to music", "Три шага до музыки", "Trzy kroki do muzyki", "Drei Schritte zur Musik", "Tres pasos hasta la música";
    SoloistWhy: "Звук грає Soloist, маленька програма від Spotify.", "The sound comes from Soloist, a small program by Spotify.", "Звук играет Soloist, маленькая программа от Spotify.", "Dźwięk odtwarza Soloist, mały program od Spotify.", "Den Ton spielt Soloist, ein kleines Programm von Spotify.", "El sonido lo reproduce Soloist, un pequeño programa de Spotify.";
    StepInstall: "Встановіть Soloist", "Install Soloist", "Установите Soloist", "Zainstaluj Soloist", "Soloist installieren", "Instala Soloist";
    StepInstallWhy: "Програма завантажить його зі Spotify і перевірить підпис.", "The program gets it from Spotify and checks its signature.", "Программа скачает его у Spotify и проверит подпись.", "Program pobierze go ze Spotify i sprawdzi podpis.", "Das Programm lädt ihn von Spotify und prüft die Signatur.", "El programa lo descarga de Spotify y comprueba su firma.";
    StepKey: "Додайте ключ", "Add your key", "Добавьте ключ", "Dodaj klucz", "Schlüssel hinzufügen", "Añade tu clave";
    StepKeyWhy: "Створіть ключ на сторінці Spotify, скопіюйте його й натисніть «Вставити». Він зберігається зашифрованим.", "Create a key on Spotify’s page, copy it and press “Paste”. It is stored encrypted.", "Создайте ключ на странице Spotify, скопируйте его и нажмите «Вставить». Он хранится зашифрованным.", "Utwórz klucz na stronie Spotify, skopiuj go i naciśnij „Wklej”. Jest przechowywany w postaci zaszyfrowanej.", "Erstelle auf der Seite von Spotify einen Schlüssel, kopiere ihn und drücke „Einfügen“. Er wird verschlüsselt gespeichert.", "Crea una clave en la página de Spotify, cópiala y pulsa «Pegar». Se guarda cifrada.";
    StepPhone: "Оберіть цей пристрій", "Choose this device", "Выберите это устройство", "Wybierz to urządzenie", "Dieses Gerät wählen", "Elige este dispositivo";
    StepPhoneWhy: "Відкрийте Spotify на телефоні, увімкніть пісню й оберіть у списку пристроїв «{}». Це треба зробити один раз.", "Open Spotify on your phone, play a song and choose “{}” in the list of devices. You do this only once.", "Откройте Spotify на телефоне, включите песню и выберите в списке устройств «{}». Это нужно один раз.", "Otwórz Spotify w telefonie, włącz utwór i wybierz „{}” z listy urządzeń. Tylko raz.", "Öffne Spotify auf dem Handy, spiele einen Song und wähle „{}“ in der Geräteliste. Nur einmal nötig.", "Abre Spotify en el móvil, pon una canción y elige «{}» en la lista de dispositivos. Solo una vez.";
    ChooseFile: "Обрати файл", "Choose file", "Выбрать файл", "Wybierz plik", "Datei wählen", "Elegir archivo";
    GetKey: "Отримати ключ", "Get a key", "Получить ключ", "Pobierz klucz", "Schlüssel holen", "Obtener clave";
    Paste: "Вставити", "Paste", "Вставить", "Wklej", "Einfügen", "Pegar";
    KeyWrong: "Це не схоже на ключ. Скопіюйте його ще раз.", "That does not look like a key. Copy it again.", "Это не похоже на ключ. Скопируйте его ещё раз.", "To nie wygląda na klucz. Skopiuj go ponownie.", "Das sieht nicht wie ein Schlüssel aus. Kopiere ihn noch einmal.", "Eso no parece una clave. Cópiala de nuevo.";
    KeyStored: "Збережено зашифрованим", "Stored encrypted", "Хранится зашифрованным", "Zapisany w postaci zaszyfrowanej", "Verschlüsselt gespeichert", "Guardada y cifrada";
    KeyNone: "Скопіюйте ключ і натисніть «Вставити»", "Copy the key and press “Paste”", "Скопируйте ключ и нажмите «Вставить»", "Skopiuj klucz i naciśnij „Wklej”", "Kopiere den Schlüssel und drücke „Einfügen“", "Copia la clave y pulsa «Pegar»";
    NoKeyYet: "Ще немає ключа?", "No key yet?", "Ещё нет ключа?", "Nie masz klucza?", "Noch kein Schlüssel?", "¿Aún no tienes clave?";
    RemoveKey: "Видалити ключ", "Remove key", "Удалить ключ", "Usuń klucz", "Schlüssel entfernen", "Quitar clave";
    SoloistKey: "Ключ Soloist", "Soloist key", "Ключ Soloist", "Klucz Soloist", "Soloist-Schlüssel", "Clave de Soloist";
    SoloistProgram: "Програма Soloist", "Soloist program", "Программа Soloist", "Program Soloist", "Programm Soloist", "Programa Soloist";
    OwnSoloist: "Soloist уже завантажено", "I already have Soloist", "Soloist уже скачан", "Mam już Soloist", "Ich habe Soloist schon", "Ya tengo Soloist";
    Status: "Стан", "Status", "Состояние", "Stan", "Status", "Estado";
    SoloistOff: "Вимкнено", "Off", "Выключен", "Wyłączony", "Aus", "Desactivado";
    SoloistNoProgram: "Не встановлено", "Not installed", "Не установлен", "Nie zainstalowano", "Nicht installiert", "No instalado";
    SoloistNoKey: "Потрібен ключ", "Needs a key", "Нужен ключ", "Potrzebny klucz", "Braucht einen Schlüssel", "Necesita una clave";
    SoloistStarting: "Запускається", "Starting", "Запускается", "Uruchamianie", "Startet", "Iniciando";
    SoloistPairing: "Чекає на вибір у телефоні", "Waiting to be chosen on your phone", "Ждёт выбора в телефоне", "Czeka na wybór w telefonie", "Wartet auf die Auswahl am Handy", "Esperando a que lo elijas en el móvil";
    SoloistReady: "Готовий", "Ready", "Готов", "Gotowy", "Bereit", "Listo";
    SoloistOld: "Ця версія Soloist застаріла. Встановіть нову.", "This version of Soloist is too old. Install the new one.", "Эта версия Soloist устарела. Установите новую.", "Ta wersja Soloist jest przestarzała. Zainstaluj nową.", "Diese Version von Soloist ist zu alt. Installiere die neue.", "Esta versión de Soloist es antigua. Instala la nueva.";
    SoloistFailed: "Soloist не запустився. Спробуйте встановити його знову або перевірте ключ.", "Soloist did not start. Install it again or check the key.", "Soloist не запустился. Попробуйте установить его снова или проверьте ключ.", "Soloist się nie uruchomił. Zainstaluj go ponownie lub sprawdź klucz.", "Soloist ist nicht gestartet. Installiere ihn neu oder prüfe den Schlüssel.", "Soloist no ha arrancado. Instálalo de nuevo o comprueba la clave.";
    InstallNoDownload: "Не вдалося завантажити. Перевірте інтернет.", "The download did not work. Check your connection.", "Не удалось скачать. Проверьте интернет.", "Pobieranie nie powiodło się. Sprawdź połączenie.", "Der Download hat nicht geklappt. Prüfe deine Verbindung.", "La descarga ha fallado. Comprueba tu conexión.";
    InstallNotGenuine: "Цей файл не від Spotify, тому його не взято.", "This file is not from Spotify, so it was not used.", "Этот файл не от Spotify, поэтому он не принят.", "Ten plik nie pochodzi od Spotify, więc go odrzucono.", "Diese Datei ist nicht von Spotify und wird nicht benutzt.", "Este archivo no es de Spotify y no se ha usado.";
    InstallNoFolder: "Не вдалося записати файл на диск.", "The file could not be written.", "Не удалось записать файл на диск.", "Nie udało się zapisać pliku.", "Die Datei konnte nicht geschrieben werden.", "No se ha podido escribir el archivo.";
    InstallUnsupported: "Для цього комп’ютера Soloist немає.", "There is no Soloist for this computer.", "Для этого компьютера Soloist нет.", "Nie ma Soloist dla tego komputera.", "Für diesen Computer gibt es keinen Soloist.", "No hay Soloist para este ordenador.";
    Playback: "Відтворення", "Playback", "Воспроизведение", "Odtwarzanie", "Wiedergabe", "Reproducción";
    Output: "Вихід звуку", "Sound output", "Вывод звука", "Wyjście dźwięku", "Tonausgabe", "Salida de sonido";
    SystemOutput: "Як у системі", "Same as the system", "Как в системе", "Jak w systemie", "Wie das System", "La del sistema";
    ChosenOutput: "Обраний пристрій", "Chosen device", "Выбранное устройство", "Wybrane urządzenie", "Gewähltes Gerät", "Dispositivo elegido";
    Autoplay: "Схожа музика в кінці", "Similar music at the end", "Похожая музыка в конце", "Podobna muzyka na końcu", "Ähnliche Musik am Ende", "Música similar al final";
    Films: "Відео замість обкладинки", "Video in place of the cover", "Видео вместо обложки", "Wideo zamiast okładki", "Video statt Cover", "Vídeo en lugar de la portada";
    FilmsWhy: "Короткий ролик без звуку, якщо він є в пісні.", "A short silent clip, if the song has one.", "Короткий ролик без звука, если он есть у песни.", "Krótki klip bez dźwięku, jeśli utwór go ma.", "Ein kurzer stummer Clip, falls der Song einen hat.", "Un clip corto sin sonido, si la canción lo tiene.";
    AutoplayWhy: "Коли альбом або плейлист скінчиться, музика гратиме далі.", "Music goes on after an album or playlist ends.", "Когда альбом или плейлист закончится, музыка продолжит играть.", "Muzyka gra dalej po zakończeniu albumu lub playlisty.", "Die Musik geht nach einem Album oder einer Playlist weiter.", "La música sigue cuando acaba un álbum o una lista.";
    Appearance: "Вигляд", "Appearance", "Вид", "Wygląd", "Aussehen", "Aspecto";
    Zoom: "Масштаб", "Zoom", "Масштаб", "Powiększenie", "Zoom", "Zoom";
    ZoomWhy: "У відсотках", "In percent", "В процентах", "W procentach", "In Prozent", "En porcentaje";
    SharpCovers: "Найкращі обкладинки", "Best covers", "Лучшие обложки", "Najlepsze okładki", "Beste Cover", "Mejores portadas";
    SharpCoversWhy: "Великі картинки завжди чіткі, але завантажуються довше.", "Large pictures are always sharp but take longer to load.", "Большие картинки всегда чёткие, но загружаются дольше.", "Duże obrazy są zawsze ostre, ale wczytują się dłużej.", "Große Bilder sind immer scharf, laden aber länger.", "Las imágenes grandes siempre son nítidas, pero tardan más.";
    FrameLimit: "Кадрів за секунду", "Frames a second", "Кадров в секунду", "Klatek na sekundę", "Bilder pro Sekunde", "Fotogramas por segundo";
    FrameLimitWhy: "Менше кадрів – менше навантаження.", "Fewer frames mean less load.", "Меньше кадров – меньше нагрузка.", "Mniej klatek to mniejsze obciążenie.", "Weniger Bilder bedeuten weniger Last.", "Menos fotogramas, menos carga.";
    LikeScreen: "Як екран", "Like the screen", "Как экран", "Jak ekran", "Wie der Bildschirm", "Como la pantalla";
    LessMotion: "Менше руху", "Less motion", "Меньше движения", "Mniej ruchu", "Weniger Bewegung", "Menos movimiento";
    TextSize: "Розмір тексту", "Text size", "Размер текста", "Rozmiar tekstu", "Textgröße", "Tamaño del texto";
    HighlightBy: "Підсвічувати", "Highlight", "Подсвечивать", "Podświetlaj", "Hervorheben", "Resaltar";
    ByFill: "Поступово", "Gradually", "Плавно", "Stopniowo", "Allmählich", "Gradual";
    ByWord: "Слово", "Word", "Слово", "Słowo", "Wort", "Palabra";
    ByLine: "Рядок", "Line", "Строку", "Wers", "Zeile", "Línea";
    LyricsShift: "Зсув тексту", "Lyrics timing", "Сдвиг текста", "Przesunięcie tekstu", "Zeitversatz", "Ajuste de la letra";
    Program: "Програма", "Program", "Программа", "Program", "Programm", "Programa";
    StartWithSystem: "Запускати разом із Windows", "Start with Windows", "Запускать вместе с Windows", "Uruchamiaj z Windows", "Mit Windows starten", "Iniciar con Windows";
    CloseToTray: "Хрестик ховає вікно", "Closing hides the window", "Крестик прячет окно", "Zamknięcie ukrywa okno", "Schließen versteckt das Fenster", "Cerrar oculta la ventana";
    CloseToTrayWhy: "Музика гратиме далі, а значок залишиться біля годинника.", "Music goes on, with an icon next to the clock.", "Музыка продолжит играть, а значок останется возле часов.", "Muzyka gra dalej, a ikona zostaje przy zegarze.", "Die Musik läuft weiter, mit einem Symbol neben der Uhr.", "La música sigue, con un icono junto al reloj.";
    CoverSpace: "Місце для обкладинок, МБ", "Space for covers, MB", "Место для обложек, МБ", "Miejsce na okładki, MB", "Platz für Cover, MB", "Espacio para portadas, MB";
    CoverSpaceWhy: "Старі обкладинки видаляються самі.", "Old covers are removed by themselves.", "Старые обложки удаляются сами.", "Stare okładki usuwają się same.", "Alte Cover werden von selbst entfernt.", "Las portadas antiguas se borran solas.";
    ClearCovers: "Збережені обкладинки", "Stored covers", "Сохранённые обложки", "Zapisane okładki", "Gespeicherte Cover", "Portadas guardadas";
    Keyboard: "Клавіші", "Keyboard", "Клавиши", "Klawisze", "Tasten", "Teclado";
    KeyPlay: "Слухати або пауза", "Play or pause", "Слушать или пауза", "Odtwarzanie lub pauza", "Wiedergabe oder Pause", "Reproducir o pausar";
    KeySkip: "Попередня й наступна пісня", "Previous and next song", "Предыдущая и следующая песня", "Poprzedni i następny utwór", "Voriger und nächster Song", "Canción anterior y siguiente";
    KeySeek: "5 секунд назад і вперед", "5 seconds back and forward", "5 секунд назад и вперёд", "5 sekund wstecz i naprzód", "5 Sekunden zurück und vor", "5 segundos atrás y adelante";
    KeyWay: "Сторінка назад і вперед", "Page back and forward", "Страница назад и вперёд", "Strona wstecz i dalej", "Seite zurück und vor", "Página atrás y adelante";
    AboutProgram: "Про програму", "About the program", "О программе", "O programie", "Über das Programm", "Acerca del programa";
    NotFromSpotify: "Незалежна програма, не від Spotify", "An independent program, not made by Spotify", "Независимая программа, не от Spotify", "Niezależny program, nie od Spotify", "Ein unabhängiges Programm, nicht von Spotify", "Un programa independiente, no de Spotify";
    CopyDebug: "Дані для помилки", "Copy debug info", "Данные об ошибке", "Kopiuj dane diagnostyczne", "Fehlerdaten kopieren", "Copiar datos de depuración";
    OtherDevices: "Інші пристрої (бета)", "Other devices (beta)", "Другие устройства (бета)", "Inne urządzenia (beta)", "Andere Geräte (Beta)", "Otros dispositivos (beta)";
    OtherDevicesWhy: "Показує, що грає на телефоні чи телевізорі, і керує цим.", "Shows and controls what plays on your phone or TV.", "Показывает, что играет на телефоне или телевизоре, и управляет этим.", "Pokazuje i steruje tym, co gra na telefonie lub telewizorze.", "Zeigt und steuert, was auf dem Handy oder Fernseher läuft.", "Muestra y controla lo que suena en el móvil o la tele.";
    ThisComputer: "Цей комп'ютер", "This computer", "Этот компьютер", "Ten komputer", "Dieser Computer", "Este ordenador";
    NoOtherDevices: "Інших пристроїв не видно", "No other devices found", "Других устройств не видно", "Nie widać innych urządzeń", "Keine anderen Geräte gefunden", "No se ven otros dispositivos";
    InDiscord: "Показувати пісню в Discord", "Show the song in Discord", "Показывать песню в Discord", "Pokazuj utwór na Discordzie", "Song in Discord zeigen", "Mostrar la canción en Discord";
    InDiscordWhy: "Друзі бачать, що ви слухаєте.", "Friends see what you are listening to.", "Друзья видят, что вы слушаете.", "Znajomi widzą, czego słuchasz.", "Freunde sehen, was du hörst.", "Tus amigos ven lo que escuchas.";
    Quit: "Закрити програму", "Quit", "Закрыть программу", "Zakończ", "Beenden", "Salir";
    StartLiked: "Натисніть, щоб увімкнути улюблені", "Press play for Liked Songs", "Нажмите, чтобы включить любимые", "Naciśnij, by włączyć polubione", "Drück auf Play für Lieblingssongs", "Pulsa para oír tus favoritas";
    Nothing: "Нічого", "Nothing", "Ничего", "Nic", "Nichts", "Nada";
}

pub fn kind(kind: Kind) -> &'static str {
    t(match kind {
        Kind::Track => T::Song,
        Kind::Album => T::Album,
        Kind::Artist => T::Artist,
        Kind::Playlist | Kind::LikedSongs | Kind::YourEpisodes => T::Playlist,
        Kind::Folder => T::Folder,
        Kind::Show => T::Podcast,
        Kind::Audiobook => T::Audiobook,
        Kind::Episode => T::Episode,
        Kind::User => T::Profile,
        Kind::Genre => T::Genre,
        Kind::Author => T::Author,
        Kind::Other => return "",
    })
}

pub fn album_type(kind: AlbumType) -> &'static str {
    match kind {
        AlbumType::Album => t(T::Album),
        AlbumType::Single => t(T::Single),
        AlbumType::Ep => "EP",
        AlbumType::Compilation => t(T::Compilation),
    }
}

/// The word for this number. `forms` are those for 1, 2 and 5. Other than Slavic languages use
/// the first and the last.
fn plural(n: u64, forms: [&'static str; 3]) -> &'static str {
    let (ten, hundred) = (n % 10, n % 100);
    let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
    let one = match language() {
        Language::Ukrainian | Language::Russian => ten == 1 && hundred != 11,
        _ => n == 1,
    };
    match language() {
        _ if one => forms[0],
        Language::Ukrainian | Language::Russian | Language::Polish if few => forms[1],
        _ => forms[2],
    }
}

type Forms = [[&'static str; 3]; 6];

fn counted(n: u64, forms: &Forms) -> String {
    format!("{} {}", number(n), plural(n, forms[language() as usize]))
}

pub fn songs(n: u64) -> String {
    const F: Forms = [["пісня", "пісні", "пісень"], ["song", "", "songs"], ["песня", "песни", "песен"], ["utwór", "utwory", "utworów"], ["Song", "", "Songs"], ["canción", "", "canciones"]];
    counted(n, &F)
}

pub fn minutes(n: u64) -> String {
    const F: Forms = [["хвилина", "хвилини", "хвилин"], ["minute", "", "minutes"], ["минута", "минуты", "минут"], ["minuta", "minuty", "minut"], ["Minute", "", "Minuten"], ["minuto", "", "minutos"]];
    counted(n, &F)
}

pub fn days_left(n: u64) -> String {
    const F: Forms = [["день лишився", "дні лишилося", "днів лишилося"], ["day left", "", "days left"], ["день остался", "дня осталось", "дней осталось"], ["dzień pozostał", "dni pozostały", "dni pozostało"], ["Tag übrig", "", "Tage übrig"], ["día restante", "", "días restantes"]];
    counted(n, &F)
}

pub fn listeners(n: u64) -> String {
    const F: Forms = [["слухач за місяць", "слухачі за місяць", "слухачів за місяць"], ["monthly listener", "", "monthly listeners"], ["слушатель за месяц", "слушателя за месяц", "слушателей за месяц"], ["słuchacz w miesiącu", "słuchacze w miesiącu", "słuchaczy w miesiącu"], ["Hörer im Monat", "", "Hörer im Monat"], ["oyente mensual", "", "oyentes mensuales"]];
    counted(n, &F)
}

pub fn followers(n: u64) -> String {
    const F: Forms = [["підписник", "підписники", "підписників"], ["follower", "", "followers"], ["подписчик", "подписчика", "подписчиков"], ["obserwujący", "obserwujących", "obserwujących"], ["Follower", "", "Follower"], ["seguidor", "", "seguidores"]];
    counted(n, &F)
}

/// With marks between thousands, as the language writes them.
pub fn number(n: u64) -> String {
    let mark = match language() {
        Language::English => ',',
        Language::German | Language::Spanish => '.',
        _ => '\u{a0}',
    };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(mark);
        }
        out.push(d);
    }
    out
}

/// `3:07` or `1:02:03`.
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// `2 hr 7 min`.
pub fn duration(ms: u64) -> String {
    let (hour, minute, second) = match language() {
        Language::Ukrainian => ("год", "хв", "с"),
        Language::English => ("hr", "min", "sec"),
        Language::Russian => ("ч", "мин", "с"),
        Language::Polish => ("godz.", "min", "s"),
        Language::German => ("Std.", "Min.", "Sek."),
        Language::Spanish => ("h", "min", "s"),
    };
    let s = ms / 1000;
    match (s / 3600, s / 60 % 60) {
        (0, 0) => format!("{s} {second}"),
        (0, m) => format!("{m} {minute}"),
        (h, 0) => format!("{h} {hour}"),
        (h, m) => format!("{h} {hour} {m} {minute}"),
    }
}

const MONTHS: [[&str; 12]; 6] = [
    ["січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада", "грудня"],
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"],
    ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"],
    ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
];

fn written(year: u32, month: u32, day: u32, this_year: u32) -> String {
    let Some(name) = MONTHS[language() as usize].get(month.wrapping_sub(1) as usize) else { return year.to_string() };
    let same = year == this_year;
    match language() {
        Language::English if same => format!("{name} {day}"),
        Language::English => format!("{name} {day}, {year}"),
        Language::German if same => format!("{day}. {name}"),
        Language::German => format!("{day}. {name} {year}"),
        Language::Spanish if same => format!("{day} de {name}"),
        Language::Spanish => format!("{day} de {name} de {year}"),
        _ if same => format!("{day} {name}"),
        _ => format!("{day} {name} {year}"),
    }
}

/// From the start of an ISO date. A year alone stays a year.
pub fn date(iso: &str) -> String {
    let mut parts = iso.get(..10).unwrap_or(iso).split('-').map(|p| p.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
        (Some(y), Some(m), Some(d)) => written(y, m, d, 0),
        (Some(y), ..) => y.to_string(),
        _ => String::new(),
    }
}

/// The days since 1970 of a date, by the usual calendar.
fn days(year: u32, month: u32, day: u32) -> i64 {
    let (y, m) = (i64::from(year) - i64::from(month <= 2), i64::from(month));
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * ((m + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// "Today", "Yesterday" or the date.
pub fn day(d: &Day) -> String {
    let today = crate::system::today();
    match days(today.0, today.1, today.2) - days(d.year, d.month, d.day) {
        0 => t(T::Today).into(),
        1 => t(T::Yesterday).into(),
        _ => written(d.year, d.month, d.day, today.0),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The language is one for the whole program, tests must take turns.
    pub(crate) static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn every_text_is_there_in_every_language() {
        for text in T::ALL {
            for (l, own) in Language::ALL.iter().zip(text.all()) {
                assert!(!own.trim().is_empty() && own.trim() == *own, "{text:?} {l:?}");
                assert_eq!(own.contains("{}"), text.all()[1].contains("{}"), "{text:?} {l:?}");
                let cyrillic = own.chars().any(|c| ('а'..='я').contains(&c));
                let slavic = matches!(l, Language::Ukrainian | Language::Russian);
                assert!(!cyrillic || slavic, "{text:?} {l:?} has letters of another language");
                assert!(!matches!(l, Language::Ukrainian) || !own.contains(['ы', 'э', 'ъ', 'ё']), "{text:?} is Russian");
                assert!(!matches!(l, Language::Russian) || !own.contains(['і', 'ї', 'є', 'ґ']), "{text:?} is Ukrainian");
            }
        }
    }

    #[test]
    fn numbers_and_plurals() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let say = |l, n| {
            set_language(l);
            songs(n)
        };
        for (n, uk, ru, pl) in [(1, "пісня", "песня", "utwór"), (3, "пісні", "песни", "utwory"), (5, "пісень", "песен", "utworów"), (11, "пісень", "песен", "utworów"), (21, "пісня", "песня", "utworów"), (22, "пісні", "песни", "utwory"), (112, "пісень", "песен", "utworów")] {
            assert_eq!(say(Language::Ukrainian, n), format!("{n} {uk}"));
            assert_eq!(say(Language::Russian, n), format!("{n} {ru}"));
            assert_eq!(say(Language::Polish, n), format!("{n} {pl}"));
        }
        assert_eq!(say(Language::Spanish, 1), "1 canción");
        assert_eq!((say(Language::English, 0), say(Language::English, 28_406_227)), ("0 songs".into(), "28,406,227 songs".into()));
        assert_eq!((clock(187_999), clock(3_723_000), duration(7_620_000), duration(59_000)), ("3:07".into(), "1:02:03".into(), "2 hr 7 min".into(), "59 sec".into()));
        assert_eq!((date("2026-12-22T10:00:00Z"), date("1998"), date("")), ("December 22, 2026".into(), "1998".into(), String::new()));
        assert_eq!((days(1970, 1, 1), days(2024, 3, 1) - days(2024, 2, 28), days(2026, 12, 24)), (0, 2, 20_811));
    }

    #[test]
    fn the_language_of_the_system() {
        assert_eq!(Language::of_locale("uk-UA"), Language::Ukrainian);
        assert_eq!(Language::of_locale("fr-FR"), Language::English);
        assert_eq!(Language::of_locale(""), Language::English);
    }
}
