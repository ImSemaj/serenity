import QtQuick
import "words.js" as Words

/* Each part shows as soon as it has loaded. */
Page {
    id: page
    readonly property bool active: visible && !app.playerOpen
    property var watching: []
    property var everyWatching: []
    property var shelves: ({})
    property var chosen: []
    property bool loaded: false
    property bool settled: false
    property string chosenFrom
    property string problem
    property int round: 0
    readonly property var used: app.settings.libraries.filter(library => library.used).map(library => library.id)
    readonly property var newest: {
        const all = []
        for (const id of used) for (const title of shelves[id] || []) all.push(title)
        return all.sort((a, b) => b.added - a.added)
    }
    readonly property var featured: app.settings.source !== "recent" && chosen.length ? chosen : settled ? newest.filter(title => title.images.backdrop).slice(0, 15) : []
    bottomPadding: Theme.fluid(36, 0.035 * Theme.width, 120)

    /* The first time, each part shows as soon as it's there. After that, only what changed is touched. */
    function load() {
        const mine = ++round, first = !loaded, found = {}
        let left = app.settings.libraries.length
        const fresh = (then, last) => answer => {
            if (mine !== page.round) return
            if (answer.ok) { then(answer.value); page.loaded = true; page.problem = "" }
            else if (answer.code === "signed-out") app.fail(answer)
            else if (!page.loaded) page.problem = answer.message
            if (last) last()
        }
        app.ask("watching", {}, fresh(value => {
            if (!Words.same(page.watching, value.shown)) page.watching = value.shown
            if (first) app.ask("opened", { what: "Continue watching" })
            if (!Words.same(page.everyWatching, value.all)) page.everyWatching = value.all
        }))
        for (const { id } of app.settings.libraries) app.ask("shelf", { id }, fresh(value => { found[id] = value; if (first) page.shelves = Object.assign({}, page.shelves, { [id]: value }) }, () => {
            if (--left) return
            const all = Object.assign({}, page.shelves, found)
            if (!Words.same(all, page.shelves)) page.shelves = all
            page.settled = true
            if (first) app.ask("opened", { what: "all of Home" })
        }))
        const from = [app.settings.source, ...used].sort().join()
        if (app.settings.source !== "recent") app.ask("featured", {}, fresh(value => { if (!page.chosen.length || from !== page.chosenFrom) { page.chosen = value; page.chosenFrom = from } }))
    }

    Connections {
        target: app
        function onRefresh() { page.load() }
        function onSourcesChanged() { page.load() }
    }
    Component.onCompleted: load()

    Column {
        visible: page.problem !== ""
        x: Theme.edge
        topPadding: 0.26 * page.height
        spacing: 14
        T { text: "Can’t load your library"; font.pixelSize: 2 * Theme.base; font.weight: Font.DemiBold }
        T { text: page.problem }
        Btn { kind: "solid"; text: "Try again"; onClicked: { page.problem = ""; app.loadSettings(); page.load() } }
    }
    MediaBar { width: page.width; visible: page.problem === ""; titles: page.featured; expected: !page.settled; watching: page.everyWatching; active: page.active }

    Repeater {
        model: app.settings.topRows
        Loader {
            required property var modelData
            required property int index
            width: page.width
            active: modelData.shown && page.problem === ""
            visible: active && item !== null && item.filled
            sourceComponent: ({ watching: watchingRow, recent: recentRow, pick: pickRow })[modelData.id]
            // The first row sits closer to the picture above it.
            onLoaded: if (index === 0) item.above = 4
        }
    }
    Repeater {
        model: app.settings.libraries.filter(library => library.shown)
        Strip {
            required property var modelData
            visible: (page.shelves[modelData.id] || []).length > 0
            above: Theme.fluid(22, 0.017 * Theme.width, 58)
            heading: modelData.name
            action: "See all"
            onActed: app.openLibrary(modelData.id)
            id: shelf
            items: page.shelves[modelData.id] || []
            delegate: Poster { required property int index; title: shelf.at(index); width: Theme.smallPoster }
        }
    }

    Component {
        id: watchingRow
        Strip {
            filled: page.watching.length > 0
            heading: "Continue watching"
            arrowsAlways: true
            id: watchingStrip
            items: page.watching
            delegate: WideCard {
                required property int index
                title: watchingStrip.at(index)
                width: Theme.wide
                onMenu: (x, y) => { const at = mapToItem(page.contentItem, x, y); cardMenu.show(title, at.x, at.y) }
            }
        }
    }
    Component {
        id: recentRow
        Strip {
            filled: page.newest.length > 0
            heading: "Recently added"
            action: "See everything"
            onActed: app.openLibrary(null, { by: "added", descending: true })
            id: recentStrip
            items: page.newest.slice(0, 20)
            delegate: Poster { required property int index; title: recentStrip.at(index); width: Theme.poster }
        }
    }
    Component { id: pickRow; PickRow { width: page.width } }

    data: Choices {
        id: cardMenu
        property var title
        marks: false
        parent: page.contentItem
        function show(title, x, y) {
            cardMenu.title = title
            cardMenu.x = x
            cardMenu.y = y
            options = [
                { value: "hide", text: "Hide until I play it again" }, title.pinned ? { value: "unpin", text: "Unpin" } : { value: "pin", text: "Pin to the front" },
                { value: "watched", text: "Mark watched" }, title.resumeMs > 0 && { value: "over", text: "Start over" }, { value: "open", text: title.kind === "Episode" ? "Go to series" : "Go to movie" }
            ].filter(each => each)
            open()
        }
        onChosen: value => {
            const title = cardMenu.title, id = Words.group(title), name = Words.nameOf(title)
            const shelf = (action, then) => app.ask("change-shelf", { id, action, name }, answer => { if (!answer.ok) return app.fail(answer); page.load(); if (then) then() })
            close()
            if (value === "hide") shelf("hide", () => app.say({ text: name + " is hidden until you play it again.", button: "Undo", act: () => shelf("show") }))
            else if (value === "pin" || value === "unpin") shelf(value)
            else if (value === "over") app.play(title, true)
            else if (value === "open") app.open(title)
            else {
                const mark = (watched, then) => app.ask("set-watched", { id: title.id, watched }, answer => { if (!answer.ok) return app.fail(answer); app.refresh(); if (then) then() })
                mark(true, () => app.say({ text: Words.join([name, title.kind === "Episode" && Words.place(title)], " ") + " is marked watched.", button: "Undo", act: () => mark(false) }))
            }
        }
    }
}
