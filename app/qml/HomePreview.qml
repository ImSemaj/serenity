import QtQuick
import "words.js" as Words

/* The home screen in miniature, with the same proportions, so a change shows right away. */
Column {
    id: preview
    /* The real one, for its titles. */
    property var home
    property real most: 600
    readonly property real k: width / Theme.width
    readonly property var hero: home && home.featured.length ? home.featured[0] : null
    readonly property var names: ({ watching: "Continue watching", recent: "Recently added", pick: "Can’t decide?" })
    spacing: 14

    component Mini: Column {
        id: mini
        property string heading
        property var pictures: []
        property real card
        property real ratio
        readonly property real gap: Math.max(3, Theme.gap * preview.k)
        x: Theme.edge * preview.k
        width: preview.width - x
        visible: pictures.length > 0
        topPadding: 12
        spacing: 5
        T { width: parent.width; text: mini.heading; font.pixelSize: 0.72 * Theme.base; font.weight: Font.Medium }
        Item {
            width: parent.width
            height: mini.card / mini.ratio
            clip: true
            Row {
                spacing: mini.gap
                Repeater {
                    // One more than fits, because the last one is cut off there too.
                    model: Math.min(mini.pictures.length, Math.ceil(mini.width / Math.max(1, mini.card + mini.gap)))
                    Rectangle {
                        required property int index
                        width: mini.card; height: mini.card / mini.ratio; radius: 5
                        color: Qt.rgba(1, 1, 1, 0.07)
                        Art { anchors.fill: parent; radius: 5; aim: 0.5; source: mini.pictures[index] || "" }
                    }
                }
            }
        }
    }

    T { text: "Your home screen"; font.pixelSize: 1.3 * Theme.base; font.weight: Font.DemiBold }
    Rectangle {
        width: parent.width
        height: Math.min(view.contentHeight, preview.most - y)
        radius: 14
        color: Theme.ground
        Accessible.role: Accessible.Pane
        Accessible.name: "Preview of your home screen"
        Flickable {
            id: view
            anchors.fill: parent
            contentHeight: rows.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            Glide { view: view; enabled: view.contentHeight > view.height + 1 }
            Column {
                id: rows
                width: view.width
                bottomPadding: 18
                Item {
                    width: parent.width
                    height: visible ? Theme.fluid(500, 0.266 * Theme.width, 916) * preview.k : 0
                    visible: preview.hero !== null
                    Art { anchors.fill: parent; radius: 14; source: preview.hero ? preview.hero.images.backdrop || "" : "" }
                    Rectangle { anchors.fill: parent; gradient: Gradient { GradientStop { position: 0.35; color: Theme.tint(0) } GradientStop { position: 1; color: Theme.tint(1) } } }
                    T { x: Theme.edge * preview.k; width: parent.width - 2 * x; anchors { bottom: parent.bottom; bottomMargin: 6 } text: preview.hero ? preview.hero.name : ""; font.pixelSize: Math.max(18, 0.034 * preview.width); font.weight: Font.DemiBold }
                }
                Repeater {
                    model: preview.home ? app.settings.topRows.filter(row => row.shown) : []
                    Mini {
                        required property var modelData
                        heading: preview.names[modelData.id]
                        pictures: modelData.id === "watching" ? preview.home.watching.map(Words.wide) : modelData.id === "recent" ? preview.home.newest.slice(0, 20).map(title => title.images.poster) : preview.home.featured.slice(-1).map(title => title.images.backdrop)
                        card: (modelData.id === "watching" ? Theme.wide : modelData.id === "recent" ? Theme.poster : Theme.width - 2 * Theme.edge) * preview.k
                        ratio: modelData.id === "watching" ? 16 / 9 : modelData.id === "recent" ? 2 / 3 : 6
                    }
                }
                Repeater {
                    model: preview.home ? app.settings.libraries.filter(library => library.shown) : []
                    Mini {
                        required property var modelData
                        heading: modelData.name
                        pictures: (preview.home.shelves[modelData.id] || []).map(title => title.images.poster)
                        card: Theme.smallPoster * preview.k
                        ratio: 2 / 3
                    }
                }
            }
        }
        Rectangle { anchors.fill: parent; radius: 14; color: "transparent"; border.width: 1; border.color: Qt.rgba(1, 1, 1, 0.2) }
    }
}
