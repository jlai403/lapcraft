package io.github.jlai403.lapcraft.app.ui

import androidx.compose.ui.graphics.vector.ImageVector

internal object FilterIcons {
    // filter_alt: a funnel reads as "filter"; Material's filter_list and sort share one glyph.
    val Filter: ImageVector = vectorIcon(
        "Filter",
        "M4.25 5.61C6.27 8.2 10 13 10 13v6c0 .55.45 1 1 1h2c.55 0 1-.45 1-1v-6s3.72-4.8 " +
            "5.74-7.39c.51-.66.04-1.61-.79-1.61H5.04c-.83 0-1.3.95-.79 1.61z",
    )
    val Sort: ImageVector = vectorIcon(
        "Sort",
        "M16 17.01V10h-2v7.01h-3L15 21l4-3.99h-3zM9 3L5 6.99h3V14h2V6.99h3L9 3z",
    )
    // tune: the view options (grouping + sort) glyph.
    val View: ImageVector = vectorIcon(
        "View",
        "M3 17v2h6v-2H3zM3 5v2h10V5H3zm10 16v-2h8v-2h-8v-2h-2v6h2zM7 9v2H3v2h4v2h2V9H7zm14 4v-2H11v2h10zm-6-4h2V7h4V5h-4V3h-2v6z",
    )
    // group: the community tab and the Published pill. Two figures and a crowd, the Material "group" glyph.
    val Groups: ImageVector = vectorIcon(
        "Groups",
        "M16 11c1.66 0 2.99-1.34 2.99-3S17.66 5 16 5c-1.66 0-3 1.34-3 3s1.34 3 3 3zm-8 0" +
            "c1.66 0 2.99-1.34 2.99-3S9.66 5 8 5C6.34 5 5 6.34 5 8s1.34 3 3 3zm0 2c-2.33 0-7 1.17-7 3.5V19h14" +
            "v-2.5c0-2.33-4.67-3.5-7-3.5zm8 0c-.29 0-.62.02-.97.05 1.16.84 1.97 1.97 1.97 3.45V19h6v-2.5" +
            "c0-2.33-4.67-3.5-7-3.5z",
    )
    // movie: the clapperboard beside Replay.
    val Movie: ImageVector = vectorIcon(
        "Movie",
        "M18 4l2 4h-3l-2-4h-2l2 4h-3l-2-4H8l2 4H7L5 4H4c-1.1 0-1.99.9-1.99 2L2 18" +
            "c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V4h-4z",
    )
    // download: the Fetched pill and the replay download prompt.
    val Download: ImageVector = vectorIcon(
        "Download",
        "M19 9h-4V3H9v6H5l7 7 7-7zM5 18v2h14v-2H5z",
    )
}
