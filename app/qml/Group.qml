import QtQuick

Column {
    property string title
    width: parent ? parent.width : 0
    bottomPadding: Theme.fluid(32, 0.022 * Theme.width, 64)
    T { text: title; font.pixelSize: 1.3 * Theme.base; font.weight: Font.DemiBold }
}
