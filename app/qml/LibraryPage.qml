import QtQuick
import QtQuick.Controls.Basic
import "words.js" as Words

/* A library, everything, or search results when there is a search term. */
Item {
    id: page
    property var library: null
    property var visitSort: null
    property var term: null
    readonly property bool searching: term !== null
    readonly property var own: app.settings.libraries.find(each => each.id === library)
    // Each library remembers its own. A sort that came with the visit wins until you change it.
    readonly property var sort: visitSort || (own ? own.sort : app.settings.sort)
    property var genres: []
    property var genre: null
    property bool unwatched: false
    property var titles: []
    property int total: 0
    property bool answered: false
    property bool loading: false
    property int round: 0
    property string shown
    readonly property bool scrolled: grid.contentY - grid.originY > 40
    readonly property var sorts: ({ name: ["Name", "A to Z", "Z to A"], added: ["Date added", "Oldest first", "Newest first"], year: ["Release year", "Oldest first", "Newest first"], rating: ["Rating", "Lowest first", "Highest first"], runtime: ["Length", "Shortest first", "Longest first"] })
    readonly property string wanted: JSON.stringify([library, sort, genre, unwatched, term])
    onWantedChanged: start()
    onLibraryChanged: loadGenres()
    Component.onCompleted: { start(); loadGenres() }

    function loadGenres() {
        if (searching) return
        const asked = library
        // Only a filter, so the page is fine without it.
        app.ask("genres", { library }, answer => { if (asked === page.library) page.genres = answer.ok ? answer.value : [] })
    }
    function start() {
        if (shown === wanted) return
        shown = wanted
        if (searching) return pause.restart()
        cards.clear()
        titles = []
        answered = false
        load(0)
    }
    function add(more) { for (const title of more) if (!titles.some(each => each.id === title.id)) { titles.push(title); cards.append({ at: titles.length - 1 }) } }
    function load(from) {
        const mine = ++round
        loading = true
        app.ask("browse", { library, sort, genre, unwatched, start: from }, answer => {
            if (mine !== page.round) return
            page.loading = false
            if (!answer.ok) { if (!from) page.shown = ""; return app.fail(answer) }
            page.total = answer.value.total
            page.answered = true
            page.add(answer.value.titles)
            if (!from) grid.positionViewAtBeginning()
        })
    }
    function changeSort(sort) { visitSort = null; app.changeSort(library, sort) }

    Timer {
        id: pause
        interval: 250
        onTriggered: {
            const term = page.term.trim()
            if (!term) return
            const mine = ++page.round
            app.ask("search", { term }, answer => {
                if (mine !== page.round) return
                if (!answer.ok) return app.fail(answer)
                cards.clear()
                page.titles = []
                page.answered = true
                page.add(answer.value)
                grid.positionViewAtBeginning()
            })
        }
    }
    ListModel { id: cards }

    GridView {
        id: grid
        readonly property real least: Theme.scale * Theme.fluid(140, 0.1 * Theme.width, 340)
        readonly property int columns: Math.max(1, Math.floor((width + Theme.gap) / (least + Theme.gap)))
        x: Theme.edge
        width: parent.width - 2 * Theme.edge
        height: parent.height
        model: cards
        cellWidth: Math.floor((width + Theme.gap) / columns)
        cellHeight: (cellWidth - Theme.gap) * 1.5 + Theme.gap
        cacheBuffer: 1200
        boundsBehavior: Flickable.StopAtBounds
        rightMargin: -Theme.gap
        onContentYChanged: if (!page.searching && !page.loading && page.titles.length < page.total && contentY + height > originY + contentHeight - 1200) page.load(page.titles.length)
        delegate: Poster { required property int at; title: page.titles[at]; width: grid.cellWidth - Theme.gap }
        Glide { view: grid }
        footer: Item { height: 100; width: 1 }
        header: Column {
            width: grid.width
            topPadding: Theme.fluid(100, 0.06 * Theme.width, 180)
            bottomPadding: 28
            spacing: 18
            Row {
                spacing: 20
                T { id: heading; text: page.searching ? "Results for “" + page.term.trim() + "”" : page.own ? page.own.name : page.library ? " " : "Everything"; font.pixelSize: Theme.fluid(32, 0.02 * Theme.width, 56); font.weight: Font.DemiBold }
                T { visible: !page.searching && page.answered; anchors.baseline: heading.baseline; color: Theme.quiet; text: page.total.toLocaleString(Qt.locale(), "f", 0) + (page.total === 1 ? " title" : " titles") }
            }
            Flow {
                visible: !page.searching
                width: parent.width
                spacing: 10
                Repeater {
                    model: [{ id: null, name: "All" }].concat(app.settings.libraries)
                    Btn { required property var modelData; kind: modelData.id === page.library ? "solid" : "soft"; text: modelData.name; onClicked: { page.genre = null; page.visitSort = null; page.library = modelData.id } }
                }
            }
            Flow {
                visible: !page.searching
                width: parent.width
                spacing: 10
                Drop { label: "Sort by"; prefix: "Sort by "; value: page.sort.by; options: Object.keys(page.sorts).map(by => ({ value: by, text: page.sorts[by][0] })); onChosen: by => page.changeSort({ by, descending: by !== "name" }) }
                Btn { weight: Font.Normal; radius: 12; text: page.sorts[page.sort.by][page.sort.descending ? 2 : 1]; iconAfter: page.sort.descending ? "down" : "up"; iconSize: 14; onClicked: page.changeSort({ by: page.sort.by, descending: !page.sort.descending }) }
                Drop { visible: page.genres.length > 0; label: "Genre"; value: page.genre || ""; options: [{ value: "", text: "All genres" }].concat(page.genres.map(genre => ({ value: genre.id, text: genre.name }))); onChosen: genre => page.genre = genre || null }
                Btn { radius: 12; weight: page.unwatched ? Font.Medium : Font.Normal; kind: page.unwatched ? "solid" : "soft"; text: "Unwatched only"; onClicked: page.unwatched = !page.unwatched }
            }
            Row {
                visible: page.answered && cards.count === 0
                spacing: 14
                T { anchors.verticalCenter: parent.verticalCenter; text: page.searching ? "Nothing matches that. Try fewer letters." : page.genre || page.unwatched ? "Nothing matches those filters." : "This library is empty." }
                Btn { visible: !page.searching && (page.genre !== null || page.unwatched); text: "Clear filters"; onClicked: { page.genre = null; page.unwatched = false } }
            }
        }
        ScrollBar.vertical: ScrollBar { id: bar; parent: page; x: page.width - width; height: page.height; topPadding: 70; width: 14; policy: grid.contentHeight > grid.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff; contentItem: Item { Rectangle { anchors.fill: parent; anchors.margins: 4; radius: 3; color: Qt.rgba(1, 1, 1, bar.pressed || bar.hovered ? 0.6 : 0.35) } } }
    }
}
