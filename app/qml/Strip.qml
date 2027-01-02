import QtQuick
import "words.js" as Words

/* A sideways row with arrows. */
Column {
    id: strip
    property string heading
    property Component head: null
    property string action
    /* Counted instead of handed over, so new details update the cards that are there and never rebuild the row. */
    property var items: []
    property alias delegate: list.delegate
    property alias list: list
    property bool arrowsAlways: false
    property bool filled: true
    property real above: Theme.fluid(32, 0.026 * Theme.width, 84)
    signal acted
    width: parent ? parent.width : 0
    topPadding: above

    function at(index) { return items[index] || Words.blank }
    function move(way) {
        slide.stop()
        slide.from = list.contentX
        slide.to = Math.max(-list.leftMargin, Math.min(list.contentX + way * list.width * 0.8, list.contentWidth + list.rightMargin - list.width))
        slide.start()
    }
    /* Brings a card into view. The first one, or none, goes back to the start. */
    function reveal(index) {
        slide.stop()
        list.forceLayout()
        if (index > 0) list.positionViewAtIndex(index, ListView.Contain)
        else list.contentX = list.originX - list.leftMargin
    }

    HoverHandler { id: over }
    Item {
        width: parent.width
        height: Math.max(44, custom.height)
        T { visible: strip.head === null; x: Theme.edge; anchors.verticalCenter: parent.verticalCenter; text: strip.heading; font.pixelSize: 1.3 * Theme.base; font.weight: Font.DemiBold }
        Loader { id: custom; x: Theme.edge; width: parent.width - 2 * Theme.edge - 110; sourceComponent: strip.head }
        Row {
            anchors { right: parent.right; rightMargin: Theme.edge - (more.visible ? 1.2 * Theme.base : 10); top: parent.top }
            spacing: 6
            opacity: strip.arrowsAlways || over.hovered ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 200 } }
            Btn { kind: "bare"; round: true; icon: "left"; tip: "Scroll back"; visible: list.scrolls; enabled: !list.atXBeginning; onClicked: strip.move(-1) }
            Btn { kind: "bare"; round: true; icon: "right"; tip: "Scroll forward"; visible: list.scrolls; enabled: !list.atXEnd; onClicked: strip.move(1) }
            Item { width: more.visible ? more.width : 0; height: 1 }
        }
        Btn { id: more; visible: strip.action !== ""; anchors { right: parent.right; rightMargin: Theme.edge - 1.2 * Theme.base; top: parent.top } kind: "plain"; text: strip.action; onClicked: strip.acted() }
    }
    Item { width: 1; height: 12 }
    ListView {
        id: list
        readonly property bool scrolls: contentWidth > width - leftMargin - rightMargin + 1
        width: parent.width
        height: contentItem.childrenRect.height
        orientation: ListView.Horizontal
        spacing: Theme.gap
        leftMargin: Theme.edge
        rightMargin: Theme.edge
        boundsBehavior: Flickable.StopAtBounds
        cacheBuffer: 600
        interactive: scrolls
        model: strip.items.length
        Glide { view: list; sideways: true; orientation: Qt.Horizontal; enabled: list.scrolls }
        Glide { view: list; sideways: true; acceptedModifiers: Qt.ShiftModifier; enabled: list.scrolls }
        NumberAnimation { id: slide; target: list; property: "contentX"; duration: 420; easing.type: Easing.OutCubic }
    }
}
