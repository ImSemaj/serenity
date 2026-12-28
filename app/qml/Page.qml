import QtQuick
import QtQuick.Controls.Basic

/* A page that scrolls up and down. Pages that are open behind this one keep their place. */
Flickable {
    id: page
    default property alias content: column.data
    property alias spacing: column.spacing
    property alias topPadding: column.topPadding
    property alias bottomPadding: column.bottomPadding
    property alias leftPadding: column.leftPadding
    property alias rightPadding: column.rightPadding
    readonly property bool scrolled: contentY > 40
    contentWidth: width
    contentHeight: column.implicitHeight
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    ScrollBar.vertical: ScrollBar {
        id: bar
        topPadding: 70
        width: 14
        policy: page.contentHeight > page.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
        contentItem: Item { Rectangle { anchors.fill: parent; anchors.margins: 4; radius: 3; color: Qt.rgba(1, 1, 1, bar.pressed || bar.hovered ? 0.6 : 0.35) } }
    }
    Column { id: column; width: page.width }
    Glide { view: page }
}
