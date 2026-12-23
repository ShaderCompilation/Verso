package app.versoreader.shared.home

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.library.BookRow
import coil3.ImageLoader

/** Home's global Library search screen. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeSearchScreen(
    search: HomeSearchState,
    imageLoader: ImageLoader,
    onBack: () -> Unit,
    onQueryChange: (String) -> Unit,
    onOpenBook: (BookItem) -> Unit,
    onShowDetails: (BookItem) -> Unit,
    showFormatBadges: Boolean = true,
) {
    val screenHeight = LocalWindowInfo.current.containerDpSize.height
    val headerHeight = (screenHeight * 0.09f).coerceIn(60.dp, 80.dp)
    Scaffold(modifier = Modifier.imePadding(), contentWindowInsets = WindowInsets(0, 0, 0, 0)) { padding ->
        BoxWithConstraints(
            modifier = Modifier.fillMaxSize().padding(padding).statusBarsPadding(),
        ) {
            val gutter = Layout.gutter(maxWidth)
            Column(modifier = Modifier.fillMaxSize()) {
                Row(
                    modifier = Modifier.fillMaxWidth().height(headerHeight)
                        .padding(start = (gutter - 10.dp).coerceAtLeast(0.dp), end = (gutter - 10.dp).coerceAtLeast(0.dp)),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = onBack) {
                        Icon(DesignIcons.Back, contentDescription = tr("library-back"))
                    }
                    Text(
                        text = tr("library-search"),
                        modifier = Modifier.weight(1f),
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                OutlinedTextField(
                    shape = Layout.controlShape,
                    value = search.query,
                    onValueChange = onQueryChange,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = gutter, vertical = Space.s),
                    singleLine = true,
                    placeholder = { Text(tr("library-search-placeholder")) },
                    leadingIcon = { Icon(DesignIcons.Search, contentDescription = null) },
                    trailingIcon = {
                        if (search.query.isNotEmpty()) {
                            IconButton(onClick = { onQueryChange("") }) {
                                Icon(DesignIcons.Close, contentDescription = tr("library-search-clear"))
                            }
                        }
                    },
                )
                when {
                    search.books == null -> Box(
                        modifier = Modifier.fillMaxSize(),
                        contentAlignment = Alignment.Center,
                    ) {
                        CircularProgressIndicator()
                    }
                    search.books.isEmpty() -> Box(
                        modifier = Modifier.fillMaxSize().padding(Space.xl),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = tr("library-no-results"),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyMedium,
                            textAlign = TextAlign.Center,
                        )
                    }
                    else -> LazyColumn(
                        state = rememberLazyListState(),
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(start = gutter, end = gutter, top = Space.xs, bottom = Space.xl),
                    ) {
                        items(search.books, key = { it.id }) { book ->
                            BookRow(
                                book = book,
                                imageLoader = imageLoader,
                                showFormatBadges = showFormatBadges,
                                onClick = { onOpenBook(book) },
                                onLongClick = { onShowDetails(book) },
                                onMoreClick = { onShowDetails(book) },
                            )
                        }
                    }
                }
            }
        }
    }
}
