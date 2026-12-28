import QtQuick

/* One line in settings: what it is, a word of help, and its controls. */
Item {
    id: option
    property string label
    property string help
    property bool stacked: false
    default property alias controls: controls.data
    width: parent ? parent.width : 0
    implicitHeight: (stacked ? words.height + 10 + controls.height : Math.max(words.height, controls.height)) + 30
    Column {
        id: words
        y: option.stacked ? 15 : (option.height - height) / 2
        width: option.stacked ? parent.width : parent.width - controls.width - 28
        spacing: 2
        T { width: parent.width; text: option.label; font.weight: Font.Medium; wrapMode: Text.WordWrap }
        T { visible: text !== ""; width: parent.width; text: option.help; color: Theme.quiet; font.pixelSize: 0.92 * Theme.base; wrapMode: Text.WordWrap }
    }
    Flow {
        id: controls
        spacing: 8
        readonly property real natural: {
            let all = 0
            for (let at = 0; at < children.length; at++) if (children[at].visible && children[at].width > 0) all += children[at].width + spacing
            return Math.max(0, all - spacing) + 1
        }
        width: option.stacked ? option.width : Math.min(natural, 0.72 * option.width)
        x: option.stacked ? 0 : option.width - width
        y: option.stacked ? words.y + words.height + 10 : (option.height - height) / 2
    }
    Rectangle { anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Qt.rgba(1, 1, 1, 0.14) }
}
