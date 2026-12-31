package app.versoreader.shared.dictionaries

import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.DictionaryEditResult
import app.versoreader.shared.core.DictionaryLanguage
import app.versoreader.shared.core.DictionaryManageError
import app.versoreader.shared.core.BatteryReading
import app.versoreader.shared.core.DeepLKeyResult
import app.versoreader.shared.core.DeepLTier
import app.versoreader.shared.core.DictionarySet
import app.versoreader.shared.core.InstalledDictionary
import app.versoreader.shared.core.OnlineLanguage
import app.versoreader.shared.core.PackCategory
import app.versoreader.shared.core.PackError
import app.versoreader.shared.core.PackFailure
import app.versoreader.shared.core.PackInfo
import app.versoreader.shared.core.PackKind
import app.versoreader.shared.core.PackStep
import app.versoreader.shared.core.PackVariant
import app.versoreader.shared.core.PackWorking
import app.versoreader.shared.core.PacksSnapshot
import app.versoreader.shared.core.SavedDeepLKey
import app.versoreader.shared.core.SetDictionary
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.firstlaunch.Offer
import app.versoreader.shared.firstlaunch.dictionaryOffer
import app.versoreader.shared.firstlaunch.suggestedDictionary
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class DictionariesViewModelTest {
    private val dispatcher = StandardTestDispatcher()
    private var battery = BatteryReading(percent = 80, charging = false)

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun aFinishedDownloadMovesThePackToInstalled() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(pack("en-de"), pack("en-fr")),
            working = PackWorking("en-de", PackStep.Downloading(done = 5_000_000, total = 20_000_000)),
        )
        viewModel.open()
        advanceUntilIdle()
        val during = viewModel.state.value
        assertEquals(1, core.dictionaries.packRefreshes)
        assertEquals(listOf("en-de", "en-fr"), during.available.map { it.pack.id })
        assertEquals(PackJob.Working(PackStep.Downloading(5_000_000, 20_000_000)), during.available.first().job)
        assertTrue(during.installed.isEmpty())

        val done = pack("en-de", installedVersion = "1")
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(done, pack("en-fr")),
            installed = listOf(done),
            dictionaries = listOf(InstalledDictionary("d1", "English–German", "en-de", 1200, enabled = true, unreadable = false)),
        )
        advanceUntilIdle()
        val after = viewModel.state.value
        assertEquals(listOf("en-fr"), after.available.map { it.pack.id })
        assertEquals(listOf("English–German"), after.installed.map { it.name })
        assertEquals("en-de", after.installed.single().packId)
        assertNull(after.installed.single().job)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedDownloadIsShownAndCanBeRetried() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(catalog = listOf(pack("en-de")))
        viewModel.open()
        advanceUntilIdle()
        viewModel.install("en-de")
        advanceUntilIdle()

        val refusal = PackError.NoNetwork
        core.dictionaries.packs.value = snapshot(catalog = listOf(pack("en-de")), failed = listOf(PackFailure("en-de", refusal)))
        advanceUntilIdle()
        assertEquals(PackJob.Failed(refusal), viewModel.state.value.available.single().job)

        // The Retry button installs again, with a fresh battery reading.
        battery = BatteryReading(percent = 60, charging = true)
        viewModel.install("en-de")
        advanceUntilIdle()
        assertEquals(
            listOf("en-de" to BatteryReading(80, false), "en-de" to BatteryReading(60, true)),
            core.dictionaries.installs,
        )
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedUpdateOrRemovalCanBeTriedAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        val installed = pack("en-de", installedVersion = "1")
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(installed),
            installed = listOf(installed),
            failed = listOf(PackFailure("en-de", PackError.NoNetwork)),
        )
        viewModel.open()
        advanceUntilIdle()
        assertTrue(viewModel.state.value.installed.single().idle)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun removingAsksFirstAndTheDictionaryCanBeSwitchedOff() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        val installed = pack("en-de", installedVersion = "1")
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(installed),
            installed = listOf(installed),
            dictionaries = listOf(InstalledDictionary("d1", "English–German", "en-de", null, enabled = true, unreadable = false)),
        )
        advanceUntilIdle()
        viewModel.setEnabled("d1", false)
        viewModel.askRemove("en-de")
        advanceUntilIdle()
        assertEquals(listOf("d1" to false), core.dictionaries.enabledChanges)
        assertEquals("en-de", viewModel.state.value.confirmRemove?.id)
        assertTrue(core.dictionaries.removedPacks.isEmpty())

        viewModel.confirmRemove()
        advanceUntilIdle()
        assertEquals(listOf("en-de"), core.dictionaries.removedPacks)
        assertNull(viewModel.state.value.confirmRemove)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theInstalledListKeepsTheCoreOrderAndMovesReachTheCore() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        val first = pack("en-first", installedVersion = "1", name = "First")
        val second = pack("en-second", installedVersion = "1", name = "Second")
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(first, second),
            installed = listOf(first, second),
            // The core's order, not the pack order.
            dictionaries = listOf(
                InstalledDictionary("b.ifo", "Second", "en-second", null, enabled = true, unreadable = false),
                InstalledDictionary("a.ifo", "First", "en-first", null, enabled = false, unreadable = false),
            ),
        )
        viewModel.open()
        advanceUntilIdle()
        assertEquals(listOf("Second", "First"), viewModel.state.value.installed.map { it.name })
        assertEquals(listOf(true, false), viewModel.state.value.installed.map { it.enabled })

        viewModel.moveDictionary("b.ifo", 1)
        advanceUntilIdle()
        assertEquals(listOf("b.ifo" to 1), core.dictionaries.dictionaryMoves)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theDownloadSearchGroupsTheOfferedPacksByCategory() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(
                pack("en-wordnet", category = PackCategory.EnglishExplanations, name = "English (WordNet)"),
                pack("de-en", category = PackCategory.ToEnglish, name = "German–English").copy(languageFrom = "de"),
                pack("en-moby", category = PackCategory.Thesaurus, name = "English thesaurus"),
                pack("de-de", category = PackCategory.Monolingual, name = "German (German)").copy(languageFrom = "de"),
            ),
        )
        viewModel.open()
        advanceUntilIdle()
        val all = viewModel.state.value.downloads
        assertEquals(
            listOf(
                PackCategory.EnglishExplanations,
                PackCategory.ToEnglish,
                PackCategory.Thesaurus,
                PackCategory.Monolingual,
            ),
            all.map { it.category },
        )

        viewModel.searchDownloads("german")
        val german = viewModel.state.value.downloads
        assertEquals(listOf(PackCategory.ToEnglish, PackCategory.Monolingual), german.map { it.category })
        assertEquals(listOf("German–English"), german.first().packs.map { it.pack.name })

        viewModel.searchDownloads("thesaurus")
        assertEquals(listOf(PackCategory.Thesaurus), viewModel.state.value.downloads.map { it.category })
        viewModel.searchDownloads("nothing matches")
        assertTrue(viewModel.state.value.downloads.isEmpty())

        // Opened for one language, by its code: the English packs' names and text don't count.
        viewModel.open(DictionaryLanguage("de", "German"))
        advanceUntilIdle()
        val offered = { viewModel.state.value.downloads.flatMap { group -> group.packs.map { it.pack.id } } }
        assertEquals(listOf("de-en", "de-de"), offered())
        viewModel.searchDownloads("english")
        assertEquals(listOf("de-en"), offered())
        viewModel.clearDownloadLanguage()
        assertEquals(listOf("en-wordnet", "de-en", "en-moby"), offered())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun removingOffersUndoThatPutsThePackBack() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        val installed = pack("en-de", installedVersion = "1", name = "English–German")
        core.dictionaries.packs.value = snapshot(
            catalog = listOf(installed),
            installed = listOf(installed),
            dictionaries = listOf(InstalledDictionary("d1", "English–German", "en-de", null, enabled = true, unreadable = false)),
        )
        viewModel.open()
        advanceUntilIdle()
        viewModel.askRemove("en-de")
        viewModel.confirmRemove()
        advanceUntilIdle()
        assertEquals(listOf("en-de"), core.dictionaries.removedPacks)
        assertEquals(RemovedPack("en-de", "English–German"), viewModel.state.value.removed)

        viewModel.undoRemove()
        advanceUntilIdle()
        assertEquals(listOf("en-de"), core.dictionaries.undonePacks)
        assertNull(viewModel.state.value.removed)

        // The Undo offer going away untouched leaves the pack removed and
        // its kept files deleted.
        viewModel.askRemove("en-de")
        viewModel.confirmRemove()
        advanceUntilIdle()
        viewModel.undoDismissed()
        advanceUntilIdle()
        assertNull(viewModel.state.value.removed)
        assertTrue(core.dictionaries.undonePacks.size == 1)
        assertEquals(listOf("en-de"), core.dictionaries.discardedPacks)

        // Leaving the page while Undo is offered does the same.
        viewModel.askRemove("en-de")
        viewModel.confirmRemove()
        viewModel.close()
        advanceUntilIdle()
        assertNull(viewModel.state.value.removed)
        assertEquals(listOf("en-de", "en-de"), core.dictionaries.discardedPacks)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theDownloadSearchMatchesNativeLanguageNames() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        val german = pack("en-de").copy(languageFrom = "en", languageTo = "de")
        val french = pack("en-fr").copy(languageFrom = "en", languageTo = "fr")
        core.dictionaries.packs.value = snapshot(catalog = listOf(german, french))
        viewModel.open()
        advanceUntilIdle()
        viewModel.searchDownloads("Deutsch")
        assertEquals(listOf("en-de"), viewModel.state.value.downloads.flatMap { group -> group.packs.map { it.pack.id } })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun groupsAreExposedWithTheirOrderAndReachTheCore() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(
            catalog = emptyList(),
            dictionaries = listOf(
                InstalledDictionary("a.ifo", "Alpha", null, null, enabled = true, unreadable = false),
                InstalledDictionary("b.ifo", "Beta", null, null, enabled = true, unreadable = false),
            ),
            sets = listOf(
                DictionarySet(
                    id = "default",
                    name = "Default",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("a.ifo", true), SetDictionary("b.ifo", true)),
                ),
                DictionarySet(
                    id = "at-sea",
                    name = "At sea",
                    languages = listOf("en"),
                    customOrder = false,
                    // b.ifo is missing from disk: its name comes from the id.
                    dictionaries = listOf(SetDictionary("b.ifo", true), SetDictionary("gone.ifo", false)),
                ),
            ),
        )
        viewModel.open()
        advanceUntilIdle()
        val groups = viewModel.state.value.groups
        assertEquals(listOf("Default", "At sea"), groups.map { it.name })
        assertEquals(listOf("Beta", "gone"), groups[1].dictionaries.map { it.name })
        assertEquals(listOf(true, null), groups[1].dictionaries.map { it.installed })

        viewModel.moveGroupDictionary("at-sea", "b.ifo", 0)
        viewModel.resetGroupOrder("at-sea")
        viewModel.createGroup("Russian")
        advanceUntilIdle()
        assertEquals(listOf(Triple("at-sea", "b.ifo", 0)), core.dictionaries.groupMoves)
        assertEquals(listOf("at-sea"), core.dictionaries.resetOrders)
        assertEquals(listOf("Russian"), core.dictionaries.createdSets)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun movingInOneGroupLeavesTheOthersAndTheMainListAlone() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(
            dictionaries = listOf(
                InstalledDictionary("a.ifo", "Alpha", null, null, enabled = true, unreadable = false),
                InstalledDictionary("b.ifo", "Beta", null, null, enabled = true, unreadable = false),
            ),
            sets = listOf(
                DictionarySet(
                    id = "default",
                    name = "Default",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("a.ifo", true), SetDictionary("b.ifo", true)),
                ),
                DictionarySet(
                    id = "at-sea",
                    name = "At sea",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("b.ifo", true), SetDictionary("a.ifo", true)),
                ),
                DictionarySet(
                    id = "ashore",
                    name = "Ashore",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("a.ifo", true), SetDictionary("b.ifo", true)),
                ),
            ),
        )
        viewModel.open()
        advanceUntilIdle()
        viewModel.moveGroupDictionary("at-sea", "a.ifo", 0)
        advanceUntilIdle()

        // The move is the one action the core gets, addressed to that group.
        assertEquals(listOf(Triple("at-sea", "a.ifo", 0)), core.dictionaries.groupMoves)
        assertTrue(core.dictionaries.dictionaryMoves.isEmpty())

        // The reply: only the moved group's order changes.
        core.dictionaries.packs.value = snapshot(
            dictionaries = listOf(
                InstalledDictionary("a.ifo", "Alpha", null, null, enabled = true, unreadable = false),
                InstalledDictionary("b.ifo", "Beta", null, null, enabled = true, unreadable = false),
            ),
            sets = listOf(
                DictionarySet(
                    id = "default",
                    name = "Default",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("a.ifo", true), SetDictionary("b.ifo", true)),
                ),
                DictionarySet(
                    id = "at-sea",
                    name = "At sea",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("a.ifo", true), SetDictionary("b.ifo", true)),
                ),
                DictionarySet(
                    id = "ashore",
                    name = "Ashore",
                    languages = emptyList(),
                    customOrder = true,
                    dictionaries = listOf(SetDictionary("a.ifo", true), SetDictionary("b.ifo", true)),
                ),
            ),
        )
        advanceUntilIdle()
        val groups = viewModel.state.value.groups.associateBy { it.id }
        assertEquals(listOf("Alpha", "Beta"), groups.getValue("at-sea").dictionaries.map { it.name })
        assertEquals(listOf("Alpha", "Beta"), groups.getValue("ashore").dictionaries.map { it.name })
        assertEquals(listOf("Alpha", "Beta"), viewModel.state.value.installed.map { it.name })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun choosingAGroupForTheBookReachesTheOpenSession() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val session = FakeReaderSession(bookId = "book")
        core.reader.value = session
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(
            sets = listOf(
                DictionarySet("at-sea", "At sea", emptyList(), customOrder = false, dictionaries = emptyList()),
            ),
        )
        viewModel.open()
        advanceUntilIdle()
        assertEquals("book", viewModel.state.value.bookId)
        viewModel.chooseBookSet("at-sea")
        assertEquals(listOf<String?>("at-sea"), session.dictionarySetCalls)
        assertEquals("at-sea", viewModel.state.value.bookSetId)

        // The automatic row clears the choice: the book's language decides.
        viewModel.chooseBookSet(null)
        assertEquals(listOf<String?>("at-sea", null), session.dictionarySetCalls)
        assertNull(session.dictionarySetId)
        assertNull(viewModel.state.value.bookSetId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aDeletedGroupClosesItsEditorAndClearsTheBooksChoice() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val session = FakeReaderSession(bookId = "book")
        session.dictionarySetId = "at-sea"
        core.reader.value = session
        val viewModel = DictionariesViewModel(core) { battery }
        core.dictionaries.packs.value = snapshot(
            sets = listOf(
                DictionarySet("at-sea", "At sea", emptyList(), customOrder = false, dictionaries = emptyList()),
            ),
        )
        viewModel.open()
        advanceUntilIdle()
        viewModel.openGroupEditor("at-sea")
        assertEquals("at-sea", viewModel.state.value.editingGroupId)

        core.dictionaries.packs.value = snapshot(sets = emptyList())
        advanceUntilIdle()
        assertNull(viewModel.state.value.editingGroupId)
        assertNull(viewModel.state.value.bookSetId)

        viewModel.openGroupEditor("at-sea")
        assertNull(viewModel.state.value.editingGroupId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aRefusedKeyKeepsTheOldOneAndShowsTheReason() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.credentials.deepLKey.value = SavedDeepLKey(DeepLTier.Free)
        core.credentials.deepLKeyResult = DeepLKeyResult.Invalid
        val viewModel = DictionariesViewModel(core) { battery }
        viewModel.open()
        advanceUntilIdle()
        viewModel.addKey()
        assertTrue(viewModel.state.value.keySheetOpen)

        viewModel.saveKey("not-a-key")
        advanceUntilIdle()
        assertEquals(DeepLKeyResult.Invalid, viewModel.state.value.keyError)
        assertTrue(viewModel.state.value.keySheetOpen, "the sheet stays open to correct the key")
        assertEquals(DeepLTier.Free, core.credentials.deepLKey.value?.tier, "the old key stays")
        assertEquals(listOf("not-a-key"), core.credentials.typedDeepLKeys)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun savingAKeySwitchesToDeepL() = runTest(dispatcher) {
        val core = FakeVersoCore()
        assertEquals(TranslationProvider.Google, core.settings.phoneSettings.translateProvider)
        val viewModel = DictionariesViewModel(core) { battery }
        viewModel.open()
        advanceUntilIdle()
        viewModel.addKey()
        viewModel.saveKey("abc:fx")
        advanceUntilIdle()
        assertNull(viewModel.state.value.keyError)
        assertFalse(viewModel.state.value.keySheetOpen)
        assertEquals(DeepLTier.Free, core.credentials.deepLKey.value?.tier)
        assertEquals(TranslationProvider.DeepL, core.settings.phoneSettings.translateProvider)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun removingAKeySwitchesBackToGoogle() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.credentials.deepLKey.value = SavedDeepLKey(DeepLTier.Pro)
        core.settings.phoneSettings = core.settings.phoneSettings.copy(translateProvider = TranslationProvider.DeepL)
        val viewModel = DictionariesViewModel(core) { battery }
        viewModel.open()
        advanceUntilIdle()
        viewModel.askRemoveKey()
        assertTrue(viewModel.state.value.confirmRemoveKey)
        viewModel.confirmRemoveKey()
        advanceUntilIdle()
        assertFalse(viewModel.state.value.confirmRemoveKey)
        assertFalse(viewModel.state.value.keyRemoveFailed)
        assertNull(core.credentials.deepLKey.value?.tier)
        assertEquals(TranslationProvider.Google, core.settings.phoneSettings.translateProvider)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedRemovalKeepsTheKey() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.credentials.deepLKey.value = SavedDeepLKey(DeepLTier.Free)
        core.credentials.deepLKeyResult = DeepLKeyResult.Failed
        val viewModel = DictionariesViewModel(core) { battery }
        viewModel.open()
        advanceUntilIdle()
        viewModel.askRemoveKey()
        viewModel.confirmRemoveKey()
        advanceUntilIdle()
        assertTrue(viewModel.state.value.keyRemoveFailed)
        assertEquals(DeepLTier.Free, core.credentials.deepLKey.value?.tier, "the key stays after a failed removal")
        viewModel.keyRemoveFailedShown()
        assertFalse(viewModel.state.value.keyRemoveFailed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theDefaultTargetFollowsTheAppLanguageAndIsntSaved() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.online.languages = listOf(OnlineLanguage("en", "English"), OnlineLanguage("fr", "French"))
        val viewModel = DictionariesViewModel(core) { battery }
        viewModel.open()
        advanceUntilIdle()
        val languages = viewModel.state.value.translationLanguages
        assertEquals(listOf("en", "fr"), languages.map { it.code })

        // No saved choice: the app's language shows when the service takes it, else English.
        assertEquals("fr", translationTarget(null, languages, "fr"))
        assertEquals("en", translationTarget(null, languages, "de"))
        // A saved choice always wins.
        assertEquals("de", translationTarget("de", languages, "fr"))
        // Showing a default never writes a setting.
        assertTrue(core.settings.updates.isEmpty())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTypedKeyNeverEntersTheUiState() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        viewModel.open()
        advanceUntilIdle()
        val typed = "0123456789abcdef:fx"
        viewModel.saveKey(typed)
        advanceUntilIdle()
        assertEquals(listOf(typed), core.credentials.typedDeepLKeys)
        assertFalse(viewModel.state.value.toString().contains(typed), "the typed key must not be kept")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aGroupWithoutLanguagesOffersWhatItsDownloadsExplainAndSetsNothing() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = DictionariesViewModel(core) { battery }
        val english = pack("en-de", installedVersion = "1")
        fun dictionary(id: String, packId: String?) =
            InstalledDictionary(id, id, packId, 10, enabled = false, unreadable = false)
        fun group(languages: List<String>) = DictionarySet(
            "g", "Study", languages, customOrder = false,
            // Side-loaded ones don't say what they explain; turned off ones don't count.
            dictionaries = listOf(SetDictionary("a", true), SetDictionary("side", true), SetDictionary("off", false)),
        )
        core.dictionaries.packs.value = snapshot(
            installed = listOf(english, pack("fr", installedVersion = "1").copy(languageFrom = "fr")),
            dictionaries = listOf(dictionary("a", "en-de"), dictionary("side", null), dictionary("off", "fr")),
            sets = listOf(group(emptyList()), DictionarySet("h", "Other", listOf("en"), false, emptyList())),
        )
        viewModel.open()
        advanceUntilIdle()
        val offered = viewModel.state.value
        assertEquals(listOf("en"), offered.groups.first().suggestedLanguages)
        assertEquals(
            listOf("en" to "Other"),
            languageMoves(listOf("en", "de"), "g", offered.groups).map { (code, holder) -> code to holder.name },
        )
        assertEquals(listOf("Study"), offered.installed.first { it.dictionaryId == "a" }.usedBy)
        assertTrue(core.dictionaries.languageChanges.isEmpty(), "a suggestion is only offered")

        // Two quick taps, with a snapshot from before the first was saved in
        // between: the second must not undo the first.
        viewModel.setGroupLanguage("g", "de", true)
        assertTrue(viewModel.state.value.groups.first().suggestedLanguages.isEmpty())
        advanceUntilIdle()
        core.dictionaries.packs.value = core.dictionaries.packs.value!!.copy(revision = 2)
        advanceUntilIdle()
        viewModel.setGroupLanguage("g", "en", true)
        advanceUntilIdle()
        assertEquals(listOf(Triple("g", "de", true), Triple("g", "en", true)), core.dictionaries.languageChanges)
        assertNull(viewModel.state.value.notice)

        // One that wasn't made is taken back; one that only wasn't saved stays.
        fun choose(code: String, failure: DictionaryEditResult): DictionaryManageError? {
            core.dictionaries.packs.value = core.dictionaries.packs.value!!.copy(revision = 3, sets = listOf(group(listOf("fr"))))
            advanceUntilIdle()
            core.dictionaries.editFailure = failure
            viewModel.setGroupLanguage("g", code, true)
            advanceUntilIdle()
            val notice = viewModel.state.value.notice ?: return null
            viewModel.noticeShown(notice.id)
            assertNull(viewModel.state.value.notice)
            return notice.error
        }
        val refused = DictionaryEditResult.Refused(DictionaryManageError.NotChanged)
        assertEquals(DictionaryManageError.NotChanged, choose("de", refused))
        assertEquals(listOf("fr"), viewModel.state.value.groups.single().languages)
        assertEquals(DictionaryManageError.SaveFailed, choose("de", DictionaryEditResult.Edited("g", saved = false)))
        assertEquals(listOf("fr", "de"), viewModel.state.value.groups.single().languages)

        // The page may have closed before the outcome: the app shows it all the same.
        core.dictionaries.editFailure = refused
        viewModel.deleteGroup("g")
        viewModel.close()
        advanceUntilIdle()
        assertEquals(DictionaryManageError.NotChanged, viewModel.state.value.notice?.error)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun onboardingOffersOneMonolingualDictionary() {
        val small = pack("de-small", category = PackCategory.Monolingual).copy(languageFrom = "de", downloadBytes = 1)
        val full = small.copy(id = "de-full", downloadBytes = 10)
        val compact = full.copy(id = "de-compact", variant = PackVariant.Compact)
        val english = small.copy(id = "en", languageFrom = "en", languageTo = "en")
        val wordnet = english.copy(id = "en-wordnet", downloadBytes = 20)
        val invalid = listOf(
            small.copy(kind = PackKind.Thesaurus), small.copy(category = PackCategory.ToEnglish),
            small.copy(languageTo = "en"),
        )
        assertNull(suggestedDictionary(invalid, "de"))
        val catalog = invalid + listOf(full, small, english, wordnet)
        assertEquals(compact, suggestedDictionary(catalog + compact, "DE-AT"))
        assertEquals(small, suggestedDictionary(catalog, "de_CH"))
        assertEquals(wordnet, suggestedDictionary(catalog, "en-US"))
        assertEquals(wordnet, suggestedDictionary(catalog, "hy"))
        assertEquals(english, suggestedDictionary(catalog - wordnet, "hy"))
    }

    @Test
    fun onboardingDistinguishesCatalogRetryFromInstallRetryAndFollowsProgress() {
        val pack = pack("en-wordnet", category = PackCategory.EnglishExplanations).copy(languageTo = "en")
        val ready = snapshot(catalog = listOf(pack))
        assertEquals(Offer.Loading, dictionaryOffer(null, "en"))
        val initial = snapshot(catalog = null)
        assertEquals(Offer.Loading, dictionaryOffer(initial, "en"))
        val offline = initial.copy(catalogError = PackError.NoNetwork)
        assertEquals(Offer.Unavailable(PackError.NoNetwork), dictionaryOffer(offline, "en"))
        assertEquals(Offer.Download(pack, null), dictionaryOffer(ready, "en"))
        val step = PackStep.Downloading(5, 10)
        val active = ready.copy(working = PackWorking(pack.id, step))
        assertEquals(Offer.Download(pack, PackJob.Working(step)), dictionaryOffer(active, "en"))
        for (error in listOf(PackError.NoNetwork, PackError.LowBattery(2, 10), PackError.NotEnoughSpace(10, 2))) {
            val failed = ready.copy(failed = listOf(PackFailure(pack.id, error)))
            assertEquals(Offer.Download(pack, PackJob.Failed(error)), dictionaryOffer(failed, "en"))
        }
        assertEquals(Offer.Installed(pack.name), dictionaryOffer(ready.copy(installed = listOf(pack)), "en"))
    }

    private fun snapshot(
        catalog: List<PackInfo>? = emptyList(),
        installed: List<PackInfo> = emptyList(),
        dictionaries: List<InstalledDictionary> = emptyList(),
        sets: List<DictionarySet> = emptyList(),
        working: PackWorking? = null,
        failed: List<PackFailure> = emptyList(),
    ) = PacksSnapshot(
        revision = 1,
        catalog = catalog,
        fetching = false,
        catalogError = null,
        installed = installed,
        dictionaries = dictionaries,
        sets = sets,
        working = working,
        queued = emptyList(),
        failed = failed,
    )

    private fun pack(
        id: String,
        installedVersion: String? = null,
        category: PackCategory = PackCategory.ToEnglish,
        name: String = "Pack $id",
    ) = PackInfo(
        id = id,
        version = "1",
        name = name,
        description = "",
        kind = PackKind.Dictionary,
        category = category,
        languageFrom = "en",
        languageTo = "de",
        variant = PackVariant.Full,
        downloadBytes = 20_000_000,
        unpackedBytes = 60_000_000,
        licence = "CC BY-SA",
        installedVersion = installedVersion,
        updateAvailable = false,
    )
}