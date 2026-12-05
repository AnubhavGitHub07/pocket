package org.onebusaway.pocket.ui.map

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Cancel
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.StopSummary
import org.onebusaway.pocket.model.ResourceStrings
import org.onebusaway.pocket.model.stopMeta
import org.onebusaway.pocket.ui.isLargeText
import org.onebusaway.pocket.ui.theme.pocketColors

/** The search field and settings button over the map. */
@Composable
fun SearchArea(
    query: String,
    onQuery: (String) -> Unit,
    onFocus: (Boolean) -> Unit,
    onSearch: () -> Unit,
    openSettings: () -> Unit,
    focusRequester: FocusRequester,
    modifier: Modifier = Modifier,
) {
    val label = stringResource(R.string.search_label)
    // A field's placeholder doesn't wrap, so at the largest text sizes it's the one word.
    val placeholder = stringResource(if (isLargeText()) R.string.search_placeholder_short else R.string.search_placeholder)
    Row(modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Surface(
            modifier = Modifier.weight(1f).heightIn(min = 48.dp),
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surface,
            shadowElevation = 3.dp,
        ) {
            Row(Modifier.padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Default.Search, contentDescription = null, tint = pocketColors.secondaryText)
                BasicTextField(
                    value = query,
                    onValueChange = { text -> onQuery(text.filterNot { it == '\n' }) },
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    maxLines = 3,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search, autoCorrectEnabled = false),
                    keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                    modifier = Modifier
                        .weight(1f)
                        .padding(horizontal = 10.dp, vertical = 12.dp)
                        .focusRequester(focusRequester)
                        .onFocusChanged { onFocus(it.isFocused) }
                        .semantics { contentDescription = label }
                        .testTag("search"),
                    decorationBox = { field ->
                        Box {
                            if (query.isEmpty()) Text(placeholder, color = pocketColors.secondaryText, maxLines = 1)
                            field()
                        }
                    },
                )
                if (query.isNotEmpty()) {
                    IconButton(onClick = { onQuery("") }) {
                        Icon(Icons.Default.Cancel, contentDescription = stringResource(R.string.clear_search), tint = pocketColors.secondaryText)
                    }
                } else {
                    Box(Modifier.size(4.dp))
                }
            }
        }
        Surface(shape = CircleShape, color = MaterialTheme.colorScheme.surface, shadowElevation = 3.dp) {
            IconButton(onClick = openSettings, modifier = Modifier.size(48.dp).testTag("settings")) {
                Icon(Icons.Outlined.Settings, contentDescription = stringResource(R.string.settings))
            }
        }
    }
}

/** Stops matching the search, under the search field. */
@Composable
fun SearchResults(
    query: String,
    results: List<StopSummary>,
    noResults: Boolean,
    problem: String?,
    onChoose: (StopSummary) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val strings = androidx.compose.runtime.remember(context) { ResourceStrings(context) }
    if (results.isEmpty() && !noResults && problem == null) return
    Surface(
        modifier = modifier.fillMaxWidth().padding(horizontal = 12.dp),
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.surface,
        shadowElevation = 6.dp,
    ) {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            val message = problem ?: if (noResults) stringResource(R.string.no_stops_match, query.trim()) else null
            if (message != null) {
                Text(
                    message,
                    color = pocketColors.secondaryText,
                    modifier = Modifier.padding(16.dp).semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            results.forEachIndexed { index, stop ->
                if (index > 0) HorizontalDivider(Modifier.padding(start = 16.dp))
                val meta = stopMeta(stop, strings)
                val detail = if (stop.routes.isEmpty()) meta else stringResource(R.string.search_result_detail, meta, stop.routes.joinToString(", "))
                Column(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button) { onChoose(stop) }
                        .testTag("result-${stop.id}")
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    Text(stop.name, color = MaterialTheme.colorScheme.onSurface)
                    Text(detail, style = MaterialTheme.typography.bodySmall, color = pocketColors.secondaryText)
                }
            }
        }
    }
}
