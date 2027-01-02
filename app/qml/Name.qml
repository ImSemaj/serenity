import QtQuick

/* Text that opens something. */
T {
    id: name
    signal clicked
    property alias hovered: area.containsMouse
    font.underline: area.containsMouse
    MouseArea { id: area; width: Math.min(parent.width, parent.contentWidth); height: parent.height; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: name.clicked() }
}
