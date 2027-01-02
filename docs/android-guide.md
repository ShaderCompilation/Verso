# Verso User Guide for Android

Verso is a calm e-reader for Android phones and tablets. This guide covers
installing it, adding books, reading, looking words up, listening to
audiobooks and keeping your reading safe.

---

## 1. Install, update and uninstall

**Requirements:** a phone, tablet or e-reader with Android **8.0** or later.

**Which file to choose:** most devices need the main file,
`verso-<version>.apk`. It is for 64-bit devices, as most from recent years are.
Older devices, and many e-readers, are 32-bit and won't install it. They need
`verso-<version>-armv7.apk`. If you aren't sure, try the main file first: nothing
happens to your device if it doesn't fit. The 32-bit version does the same
things, but it can't open an EPUB larger than 2 GB.

1. On your phone or tablet, open
   [verso-reader.app/download](https://verso-reader.app/download) and download
   the Verso APK. It comes from Verso's release on GitHub. The link to the
   32-bit file is under the main button.
2. Open the downloaded file.
3. Android asks you to allow installs from this source, usually your browser
   or your files app. Allow it, go back and tap **Install**. The wording of
   these screens differs between devices.

**On an e-ink device:** Verso works, but it doesn't control how the screen
refreshes, so you may see traces of earlier pages. Turn off animations during the
setup, or later in **Settings → Appearance**.

**First launch:** a short setup lets you choose a folder of books, pick how
Verso looks, set up your text, try word lookup and a short readaloud demo (with
an optional sample readaloud download) and choose your tap zones. You can
change these choices later in **Settings**. Opening a book also ends the setup.

**Update:** Verso doesn't update itself. Download the newer APK from
[verso-reader.app/download](https://verso-reader.app/download) and install it
over the old one. Your library, reading progress, highlights and settings stay.
To hear about new versions, you can use
[Obtainium](https://github.com/ImranR98/Obtainium), a free app that updates
other apps from their release pages. Add
`https://github.com/ShaderCompilation/Verso` to it, and it can download and
install new versions of Verso for you. If it asks which file to install, choose
the one that fits your device, as above.
To see which version you have, go to **Settings → Help and About →
Version**.

**Uninstall:** uninstall Verso as you would any other app. This removes its
data from the device:

- your reading progress, highlights, notes, bookmarks, stats and settings;
- your downloaded dictionaries;
- every book Verso keeps its own copy of, including Storyteller downloads.

If Android's backup is on, reinstalling may bring back your progress and
notes, but not your books.

Books in folders you chose stay where they are. Export your notes first if you
want to keep them (see
[Highlights, notes and bookmarks](#6-highlights-notes-and-bookmarks)).

---

## 2. Adding books

Verso can read your books where they are, or keep its own copy.

- **Add a folder:** Verso reads the books in it and in its subfolders, in
  place. The first launch offers this. Later, tap **Add** in **Library** and
  choose **Add a folder**. It is also in **Settings → Home and Library → Files
  and discovery**. You can add more than one folder, and adding one never
  replaces another.
- **Import single books:** in **Library**, tap **Add** and choose **Import
  books**.
- **Open or share from another app:** in your files app, browser or email, open
  a book with Verso or share it to Verso. You can share several at once. Verso
  keeps its own copy, because that access is temporary.

Verso reads:

- **EPUB**, **PDF** and **FB2** (also `.fbz` and `.fb2.zip`);
- **CBZ** and **CBT** comics;
- **Text** (`.txt`) and **Markdown** (`.md`, `.markdown`);
- **audiobooks** in M4B, M4A, MP3, OPUS, OGG and FLAC. A folder of audio files
  can be one audiobook.

Books must be free of DRM.

### Keeping folders up to date

After you add or change files in a chosen folder, open **Files and discovery**
and tap **Scan folders again**. The same page lists your folders and any
**Skipped files**.

To remove a folder from your library, open its **Folder actions** and choose
**Unlink folder…**. Its files stay where they are. Your progress and notes are
kept, and come back if you choose the folder again.

---

## 3. Home and Library

Verso has three tabs: **Home**, **Library** and **Notes**.

### Home

Home shows the book you are in under **Continue reading**, with more books
below it. Hold a book to open its details.

- **Search** finds books by title, author, series or genre.
- The settings button opens **Settings**.
- The reading statistics card opens your stats. Hold it for options,
  such as hiding it.

### Library

Browse your library as **Books**, **Folders**, **Authors**, **Series**,
**Genres**, **Status** or **Collections**.

The **View** button lets you:

- choose **Grid** or **List**;
- show **All**, **Books** or **Audiobooks**;
- sort by **Title**, **Author**, **Series**, **Recently read** or **Recently
  added**;
- **Select** several books at once.

The **Add** button offers **Import books**, **Add a folder** and **New collection**.
Inside a folder you added it can also make a **New folder**.

### Book actions

Hold a book in Library to see its actions:

- **Details** shows the synopsis, genres, file, notes and highlights.
- **Pin to Home** keeps it on Home. You can pin up to 3 books.
- **Hide from Home** hides it until you open it again.
- **Add to collection** puts it in a collection of your own. Deleting a
  collection keeps its books.
- **Mark finished**, **Mark unfinished** and **Mark did not finish** set its
  status.
- **Delete…** removes the book. For a book in a chosen folder, this deletes the
  original file. Verso asks first.

You can also rename and move folders and books inside a chosen folder, when the
folder allows it.

---

## 4. Reading

### Turning pages and menus

Tap the right side of the page to go forward and the left side to go back, or
swipe. Tap the middle to show the controls. In right-to-left books, the
directions swap.

To change this, open **Settings → Reading → Page turns**:

- **Tap zones:** **Edges**, **Left-handed**, **Halves** or **Swipe only**.
- **Tap the top-right corner to bookmark**.
- **Turn pages with the volume buttons:** volume down goes forward and volume
  up goes back. While a readaloud is open, the buttons change the volume.
- **Page-turn animation:** slides the page as it turns.

To keep the screen awake or lock the rotation, open **Settings → Reading →
Screen**.

### Reader controls

With the controls showing, you can:

- **Search** in the book and bookmark the page;
- drag the slider, or step between chapters;
- tap the chapter to open **Contents**, or the page to **Go to** a page or a
  percentage;
- open the text settings, or **View** for PDFs and comics;
- open your saved highlights and bookmarks;
- open **More** to **Select text**, read the **Page text**, change the
  **Reading direction** or open the settings.

After a jump, a button takes you back to the page you came from.

In **Contents**, hold a part or chapter to leave it out of your reading
progress, or to count it again.

### Links, footnotes and pictures

Tap a footnote to read it without leaving the page. Verso asks before it opens
a web link. Hold a picture to open it, then pinch to zoom.

### PDFs and comics

Pinch to zoom, or double-tap to zoom in and out. The **View** button sets how
pages fit, **Single** or **Continuous** pages, **Trim margins**, **Contrast**
and **Invert colors**. Set the defaults in **Settings → Reading → PDFs and
comics**.

You can bookmark pages in PDFs and comics. You can't select text in them, so
there are no highlights or word lookup.

### Finishing a book

Turn past the last page to finish a book. The finish screen shows your time
with it and suggests what to read next.

---

## 5. Typography and page layout

While reading, open the text settings to change **Text size**, spacing,
margins, typeface and **Brightness**. **All reading settings** opens the rest.

### Text

**Settings → Reading → Text** has:

- **Text size**, **Brightness** and **Typeface**. When a book has its own fonts,
  you can choose **Publisher font**.
- **Weight**, **Alignment**, **Line spacing**, **Word spacing** and
  **Hyphenation**.
- **Paragraph style** and the space between paragraphs.
- **Use book styles** and **Use book margins**, for the publisher's own
  formatting.

### Page layout

**Settings → Reading → Page layout** sets:

- what the **Header**, **Footer left** and **Footer right** show, such as the
  chapter, page, time left, clock or battery;
- the **Progress bar**, for the whole book or the chapter;
- **Page numbers:** screen pages, or book pages that don't change with the text
  size;
- **Two pages in landscape**, when the screen has room;
- the **Margins**.

While reading, tap a footer item to change it. Hold it to open **Page layout**.

### Themes

**Settings → Appearance** sets **Light or dark** (**Light**, **Dark**,
**Black** or **Follow system**), the app's **Theme** and **Animations**. The
launch screen uses the same light or dark choice. Before Android 12, it always
follows the phone.

**Settings → Appearance → Reading theme** sets the page colours. Choose one for
when the app is light and one for when it is dark: Light, Sepia, Dark, Black,
Nord, Dracula, GitHub or Tokyo Night.

---

## 6. Highlights, notes and bookmarks

### Highlight and add notes

Hold a word to open its card, with **Highlight**, **Note**, **Copy** and
**Select more**. To select a passage, hold and drag. Then choose
**Highlight**, **Note**, **Copy**, **Search** or **Share**.

Tap a saved highlight to change its style or colour, edit its note or delete
it. Styles are Highlight, Underline and Strikethrough. Colours are Yellow,
Orange, Blue, Pink and Green. Set your usual choice in **Settings → Reading →
Highlights**.

### Bookmarks

Tap the top-right corner of a page, or use the bookmark button in the reader
controls. A bookmark can have a note.

### The Notes tab

**Notes** gathers passages from all your books. Search them, filter by notes,
highlights, bookmarks or colour, and sort them.

To export, tap **Export notes**, choose **Markdown (.md)** or **Plain text**,
then **Save file**, **Share file** or **Copy all**. In a book, you can also
export from its list of highlights.

---

## 7. Dictionaries, Wikipedia and Translate

Hold a word to look it up. The card has three tabs: **Dictionary**,
**Wikipedia** and **Translate**.

### Dictionaries

Verso comes without dictionaries. Open **Settings → Dictionaries and
translation** and tap **Download** next to the ones you want. Once installed,
they work offline. Downloading needs the internet, and at least 20% battery or
a charger.

With a Japanese StarDict dictionary, Verso also finds conjugated words. Holding
飲 in 飲んでいた shows the entry for 飲む. For a very long form, select the whole
word instead.

Verso shows the definition from the first dictionary in your list that has the
word. Move dictionaries up or down to change the order. **Dictionary groups**
give certain languages their own set. You can also make the definition text
larger.

### Wikipedia

The **Wikipedia** tab searches Wikipedia and opens articles in the card. You
can change the language for a book, or choose **Open in browser**. It needs the
internet.

### Translate

The **Translate** tab sends the text to Google Translate as soon as you open
it. To use DeepL instead, choose it under **Service** and add your own **DeepL
API key**. The key is encrypted on your device and isn't backed up.

---

## 8. Audiobooks and readalouds

### Audiobooks

Audiobooks sit in your library next to your books. In the player you can:

- skip back and forward, and move between chapters;
- change the speed, for this book or for all books;
- set a **Sleep timer**, by minutes or to the end of the chapter;
- add bookmarks, which also appear in the **Notes** tab;
- keep listening while you browse or use other apps.

When you close the player, a small player stays above the tabs, so you can
pause or go back to the book from Home, Library or Notes.

**Settings → Audio** has **Skip silence**, **Volume boost**, **Rewind after a
pause**, the skip lengths and **Shake to extend** for the sleep timer.

### An audiobook and its ebook

If you have both, you can link them from the book's details with **Link
audiobook** or **Link ebook**. Verso may suggest a link itself. You can then
switch between reading and listening.

### Readalouds

A readaloud is an EPUB with narration built in (EPUB Media Overlays), such as
those made with Storyteller. Verso reads it aloud and marks the sentence being
spoken. Double-tap any sentence to start listening from there.

The pages turn with the narration. If you go to another page, the book stays
where you put it while the audio plays on. It follows the audio again when you
return to the page being read, or when the audio reaches the page you are on.

**Readaloud options** and **Settings → Audio** set the speed, how the sentence
is marked and **Double-tap to play**.

---

## 9. Reading stats

Open **Stats** by tapping the reading statistics card on Home. It has three
tabs: **Overview**, **Calendar** and **Books**.

- Time counts while a page is on screen with nothing over it. A page counts if
  you stay on it between 2 seconds and 5 minutes. Very short sessions aren't
  recorded.
- Page counts are screen pages, so they depend on your text size.
- Listening to an audiobook or a readaloud counts as time too. While a
  readaloud plays, its time is listening, not reading, even if you follow
  along on the page.
- The charts stack listening on top of reading in a lighter shade, and a day
  or a book you only listened to counts as read. Pages, sessions and reading
  pace come from reading alone.

You can set a **Daily goal** in time or pages. Streaks use your goal, or one
minute of reading or listening when there is no goal. For a time goal, you
choose whether listening counts.

To start over, choose **Reset all statistics** in the stats menu, or reset a
single book from its statistics. Verso asks first, and a reset can't be undone.

To hide the card on Home, turn off **Show reading statistics** in **Settings →
Home and Library**. Your history stays. To open **Stats** again, turn the
setting back on.

---

## 10. Sync and Storyteller

Both are optional and use a server of your choice.

If your server is on your home network, Android 17 and later ask you to let
Verso find **nearby devices** the first time you connect. Without it Verso can't
reach the server. If you declined, you can allow **Nearby devices** later in
Android's settings for Verso.

### Sync your reading position

**Settings → Sync → Server** offers **BookOrbit**, **KOReader**,
**CrossPoint**, **Readest** and **Other** (any server that works with
KOReader). Sign in, then tap **Test connection**.

With sync on, you can pick up where you left off on another device. Verso asks
before it moves to a newer position, unless you turn on **Go to the newest
position automatically**. Under **Match books by**, use the same choice on all
your devices.

With CrossPoint, Readest and Other, two more settings choose what to send:

- **Send book details** sends each book's title, author, language and file name
  with your position. It starts on for CrossPoint and Readest.
- **Send highlights** starts off. It sends your highlights and their notes. Nothing comes back,
  and the server may pass them on to services connected to it. Readest gets
  highlights without notes or colours.

Only EPUB books sync with Readest.

### Storyteller

If you run a Storyteller server, set it up in **Settings → Storyteller**. Then
open **Library**, tap **Add** and choose **Browse Storyteller** to
download ebooks, audiobooks and readalouds. Downloaded books work offline.

The easiest way to sign in is with your browser. Enter your server's address
and tap **Sign in with browser**. Your server's page opens, where you log in as
you usually do. Check that it shows the same code as Verso, tap **Approve** and
come back to Verso. The request ends after 15 minutes.

You can also sign in with a username and password, or with an API token that
has full access. A token that can only read can't list your library. Use one of
these if your server is too old to offer browser sign-in.

A browser or password sign-in ends if you don't use it for about 30 days. Verso
then asks you to sign in again.

Verso can also sync your reading and listening position with the server. When
another device has a newer position, Verso asks before it moves there. It
doesn't send your own position until you answer.

---

## 11. Settings

Use **Search settings** to find any setting.

- **Reading:** text, page layout, page turns, highlights, screen, and PDFs and
  comics.
- **Appearance:** theme, light or dark, reading theme and animations.
- **Audio:** playback, sleep timer, player and readalouds.
- **Home and Library:** statistics, daily goal, covers, and files and
  discovery.
- **Dictionaries and translation**, **Sync** and **Storyteller**.
- **Advanced:** **Hardware audio offload** saves battery during audiobooks on
  some phones. Turn it off if playback misbehaves.
- **Help and About:** the user guide, version, feedback, crash reports,
  licenses and credits.

---

## 12. Backup and new devices

If Android's backup or device transfer is on, it can carry Verso's settings,
reading progress, highlights, notes and stats to a new device. Android decides
when this runs, so don't rely on it alone.

It doesn't include:

- **books**, including the copies Verso keeps;
- dictionaries;
- saved passwords and keys.

To move to a new device:

1. Copy your books to it.
2. Install Verso and let Android restore its data, if it offers to.
3. If a folder shows **Needs reconnecting**, open **Folder actions** and choose
   **Reconnect**.
4. Download your dictionaries again, and sign in to Sync or Storyteller again.

For a copy you control, export your notes from the **Notes** tab.

---

## 13. Problem reports and feedback

### Crash reports

**Send crash reports** is on when you first install Verso. When Verso crashes
or stops responding, or when Android closes it because memory ran out while
you were using it, Verso sends a report to its server the next time it starts.
To turn this off, go to **Settings → Help and About**.

A report holds:

- a technical record of what went wrong;
- Verso's logs (not for memory reports);
- your phone model, Android version and processor type, and whether the phone
  has little memory;
- the app's version and build.

Saved logins and book file names are removed before sending. A report can still
contain a few words from a book.

With the setting off, Home may show **Verso ran into a problem**. Choose **View
details** to read the report, **Send report** or **Dismiss**.

### Send feedback

Open **Settings → Help and About → Send feedback** and write your message. Add
an email address under **Contact** if you want a reply. **Include diagnostic
logs** is on by default. Tap **Preview logs** to read them first, or turn it
off to send only your message, contact details and facts about your phone and
app. Your message and contact details are sent as you write them.

---

## 14. Troubleshooting

- **Verso won't install:** check that your device has Android 8.0 or later, and
  that you allowed installs from the app you opened the file with. If Android
  says that the app isn't compatible with your device, or only that it wasn't
  installed, try the other file: a 32-bit device needs
  `verso-<version>-armv7.apk`.
- **You can't choose a folder:** Android doesn't let apps use your whole
  storage or the Download folder itself. Choose or make a folder inside, such
  as a **Books** folder. Some online storage apps only give temporary access.
  Import those books instead.
- **A book is missing:** tap **Scan folders again**, then look under **Skipped
  files**. Check **View** in Library, in case it shows only books or only
  audiobooks.
- **A folder needs reconnecting:** open **Settings → Home and Library → Files
  and discovery**, then **Folder actions → Reconnect**.
- **A book won't open:** it may be DRM-protected, password-protected or
  damaged. The message says which.
- **A lookup or translation fails:** check your connection. For DeepL errors,
  check your key in **Translation settings** or switch to Google.
- **Something else:** send feedback from **Settings → Help and About**.
