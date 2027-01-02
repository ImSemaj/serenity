import QtQuick
import "words.js" as Words

Page {
    id: page
    property string itemId
    property var preview
    readonly property bool active: visible && !app.playerOpen
    property var details: null
    property var season: undefined
    property var similar: []
    property var collections: []
    property var picks: ({})
    /* A show takes a second click, because marking every episode loses your place in it. */
    property bool asking: false
    // The clicked card already knows most of this, so the page never flashes empty. An episode's page isn't its show's.
    readonly property bool isEpisode: preview.kind === "Episode" && preview.id === itemId
    readonly property var title: details ? details.title : preview
    readonly property var next: details ? details.next : null
    readonly property var seasons: details ? Array.from(new Set(details.episodes.map(episode => episode.season || 0))).sort((a, b) => (a || 999) - (b || 999)) : []
    readonly property var episodes: details ? details.episodes.filter(episode => (episode.season || 0) === season) : []
    readonly property var audio: details && details.file ? details.file.tracks.filter(track => track.kind === "audio") : []
    readonly property var subtitles: details && details.file ? details.file.tracks.filter(track => track.kind === "subtitles") : []
    readonly property var names: ({ eng: "English", fre: "French", jpn: "Japanese", kor: "Korean" })

    function load() {
        app.ask("details", { id: itemId }, answer => {
            if (!answer.ok) return app.fail(answer)
            const before = page.next ? page.next.id : ""
            if (!Words.same(page.details, answer.value)) page.details = answer.value
            if (page.season === undefined && answer.value.next) page.season = answer.value.next.season || 0
            // Picks belong to one file, so they go when the next episode comes up.
            if (before !== (answer.value.next ? answer.value.next.id : "")) page.picks = {}
        })
    }
    function shade() { if (active) app.shade(title.images.backdrop || title.images.poster) }
    onActiveChanged: shade()
    // Shows the episode you're up to when a season opens. Later updates leave the row where it is.
    onSeasonChanged: Qt.callLater(() => { list.reveal(next ? episodes.findIndex(each => each.id === next.id) : -1) })
    Connections { target: app; function onRefresh() { page.load() } }
    Component.onCompleted: {
        load()
        shade()
        if (isEpisode) return
        // Extras, so the page is fine without them.
        app.ask("similar", { id: itemId }, answer => { if (answer.ok) page.similar = answer.value })
        app.ask("collections", { id: itemId }, answer => { if (answer.ok) page.collections = answer.value })
    }

    Item {
        width: page.width
        height: Math.max(Theme.fluid(560, 0.26 * Theme.width, 900), hero.implicitHeight + 134)
        Art { anchors.fill: parent; wanted: Theme.width; source: page.title.images.backdrop || "" }
        Shades {}
        Column {
            id: hero
            x: Theme.edge
            anchors { bottom: parent.bottom; bottomMargin: 34 }
            width: Math.min(1240, page.width - 2 * Theme.edge)
            spacing: Theme.fluid(10, 0.007 * Theme.width, 22)
            Logo { title: page.title }
            T { visible: page.isEpisode; width: parent.width; text: page.title.name; font.pixelSize: 1.7 * Theme.base; font.weight: Font.DemiBold; wrapMode: Text.WordWrap }
            Row {
                spacing: 1.2 * Theme.base
                T {
                    color: Qt.rgba(1, 1, 1, 0.86)
                    text: Words.join([
                        page.isEpisode && Words.place(page.title), page.title.year, page.details && page.details.certificate,
                        (page.title.kind === "Movie" || page.isEpisode) && page.title.runtimeMs > 0 && Words.minutes(page.title.runtimeMs),
                        page.title.kind === "Series" && page.seasons.filter(each => each).length > 0 && page.seasons.filter(each => each).length + (page.seasons.filter(each => each).length === 1 ? " season" : " seasons")
                    ].concat(page.details ? page.details.genres.slice(0, 3) : [])) || " "
                }
                Row { visible: page.details !== null && page.details.score != null; spacing: 6; Glyph { name: "star"; size: 17; anchors.verticalCenter: parent.verticalCenter } T { text: page.details && page.details.score != null ? page.details.score.toFixed(1) : ""; color: Qt.rgba(1, 1, 1, 0.86) } }
                T { visible: page.details !== null && page.details.critics != null; text: page.details && page.details.critics != null ? Math.round(page.details.critics) + "% from critics" : ""; color: Qt.rgba(1, 1, 1, 0.86) }
            }
            T { visible: text !== ""; width: Math.min(parent.width, 38 * Theme.base); text: page.title.kind !== "Episode" || page.isEpisode ? page.title.overview : ""; wrapMode: Text.WordWrap; maximumLineCount: 5; font.pixelSize: 1.08 * Theme.base; lineHeight: 1.25 }
            Flow {
                width: parent.width
                spacing: 12
                topPadding: 6
                Btn { visible: page.next !== null && page.next !== undefined; kind: "solid"; big: true; icon: "play"; text: page.next ? (page.next.resumeMs ? "Resume" : "Play") + (page.next.kind === "Episode" ? " " + Words.place(page.next) : "") : ""; onClicked: app.play(page.next, false, page.picks) }
                Btn { visible: !!page.next && page.next.resumeMs > 0; big: true; text: "Start over"; onClicked: app.play(page.next, true, page.picks) }
                Btn {
                    visible: page.details !== null
                    big: true
                    text: page.asking ? "Mark every episode " + (page.title.watched ? "unwatched?" : "watched?") : page.title.watched ? "Watched" : "Mark watched"
                    onHoveredChanged: if (!hovered) page.asking = false
                    onClicked: {
                        if (page.title.kind === "Series" && !page.asking) return page.asking = true
                        page.asking = false
                        app.ask("set-watched", { id: page.itemId, watched: !page.title.watched }, answer => answer.ok ? app.refresh() : app.fail(answer))
                    }
                }
                Btn { visible: page.isEpisode && !!page.title.showId; big: true; text: "All episodes"; onClicked: app.open(page.title) }
                Btn { big: true; text: "Back"; onClicked: app.back() }
            }
            Flow {
                visible: !!page.details && !!page.details.file
                width: parent.width
                spacing: 12
                Drop { visible: page.audio.length > 1; label: "Audio"; value: page.picks.audio !== undefined ? page.picks.audio : page.details ? page.details.audioIndex : null; options: page.audio.map(track => ({ value: track.index, text: track.label })); onChosen: index => page.picks = Object.assign({}, page.picks, { audio: index }) }
                T { visible: page.audio.length <= 1; height: 44; verticalAlignment: Text.AlignVCenter; text: page.audio.length ? page.audio[0].label : "No audio"; color: Qt.rgba(1, 1, 1, 0.86) }
                Drop { visible: page.subtitles.length > 0; label: "Subtitles"; value: page.picks.subtitles !== undefined ? page.picks.subtitles : page.details ? page.details.subtitlesIndex : -1; options: [{ value: -1, text: "No subtitles" }].concat(page.subtitles.map(track => ({ value: track.index, text: track.label }))); onChosen: index => page.picks = Object.assign({}, page.picks, { subtitles: index }) }
                T { visible: page.subtitles.length === 0; height: 44; verticalAlignment: Text.AlignVCenter; text: "No subtitles in this file"; color: Qt.rgba(1, 1, 1, 0.86) }
                T { height: 44; verticalAlignment: Text.AlignVCenter; text: page.details && page.details.file ? page.details.file.quality : ""; color: Qt.rgba(1, 1, 1, 0.86) }
            }
            Row {
                visible: page.details !== null && page.details.remembered
                spacing: 8
                T { text: "These tracks are remembered for this show."; color: Qt.rgba(1, 1, 1, 0.86) }
                Name { text: "Use my settings instead"; font.underline: true; onClicked: app.ask("forget-tracks", { show: page.next.showId }, answer => { page.picks = {}; answer.ok ? page.load() : app.fail(answer) }) }
            }
        }
    }
    T { visible: page.details !== null && page.title.kind === "Series" && page.details.episodes.length === 0; leftPadding: Theme.edge; topPadding: 16; text: "This show has no episodes yet." }
    Strip {
        id: list
        visible: page.episodes.length > 0
        above: 6
        arrowsAlways: true
        heading: Words.season(page.season)
        head: page.seasons.length > 1 ? chips : null
        items: page.episodes
        delegate: WideCard { required property int index; inShow: true; title: list.at(index); width: Theme.episode }
        Component {
            id: chips
            Flow {
                spacing: 10
                Repeater { model: page.seasons; Btn { required property var modelData; kind: modelData === page.season ? "solid" : "soft"; text: Words.season(modelData); onClicked: page.season = modelData } }
            }
        }
    }
    Strip {
        visible: page.details !== null && page.details.cast.length > 0
        above: 18
        heading: "Cast"
        id: cast
        items: page.details ? page.details.cast : []
        delegate: Column {
            required property int index
            readonly property var person: cast.at(index)
            width: Theme.scale * Theme.fluid(104, 0.064 * Theme.width, 220)
            spacing: 2
            Item {
                width: 0.82 * parent.width
                height: width
                anchors.horizontalCenter: parent.horizontalCenter
                Rectangle { anchors.fill: parent; radius: width / 2; color: Qt.rgba(1, 1, 1, 0.1) }
                T { anchors.centerIn: parent; text: person.name.split(" ").map(part => part[0]).slice(0, 2).join(""); font.pixelSize: 1.4 * Theme.base; font.weight: Font.DemiBold; color: Qt.rgba(1, 1, 1, 0.6) }
                Art { anchors.fill: parent; radius: width / 2; aim: 0.2; source: person.photo || "" }
            }
            Item { width: 1; height: 8 }
            T { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: person.name; wrapMode: Text.WordWrap; maximumLineCount: 2; font.weight: Font.DemiBold }
            T { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: person.role; wrapMode: Text.WordWrap; maximumLineCount: 2; color: Theme.quiet; font.pixelSize: 0.92 * Theme.base }
        }
    }
    Repeater {
        model: page.collections.concat(page.similar.length ? [{ name: "More like this", titles: page.similar.filter(title => !page.collections.some(set => set.titles.some(each => each.id === title.id))) }] : [])
        Strip {
            required property var modelData
            visible: modelData.titles.length > 0
            above: 18
            heading: modelData.name
            id: set
            items: modelData.titles
            delegate: Poster { required property int index; title: set.at(index); width: Theme.smallPoster }
        }
    }
    Flow {
        x: Theme.edge
        width: page.width - 2 * Theme.edge
        topPadding: Theme.fluid(24, 0.02 * Theme.width, 64)
        bottomPadding: Theme.fluid(48, 0.04 * Theme.width, 130)
        spacing: Theme.fluid(32, 0.04 * Theme.width, 130)
        Repeater {
            model: page.details ? page.details.credits : []
            Column { required property var modelData; T { text: modelData.label; color: Theme.quiet; font.pixelSize: 0.92 * Theme.base } T { width: Math.min(implicitWidth, 20 * Theme.base); text: modelData.names.join(", "); wrapMode: Text.WordWrap; font.weight: Font.Medium } }
        }
    }
}
