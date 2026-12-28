import QtQuick

Rectangle {
    id: toast
    property var notice: null
    signal gone
    visible: notice !== null
    anchors.horizontalCenter: parent.horizontalCenter
    width: Math.min(820, parent.width - 40)
    height: Math.max(68, words.implicitHeight + 28)
    radius: 34
    color: "#ffffff"
    MouseArea { anchors.fill: parent }
    T { id: words; anchors { left: parent.left; leftMargin: 24; right: buttons.left; rightMargin: 14; verticalCenter: parent.verticalCenter } text: toast.notice ? toast.notice.text : ""; color: Theme.ink; wrapMode: Text.WordWrap; font.pixelSize: Math.min(18, Theme.base) }
    Row {
        id: buttons
        anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
        spacing: 6
        Btn { visible: !!toast.notice && !!toast.notice.button; kind: "dark"; text: toast.notice && toast.notice.button || ""; onClicked: { const act = toast.notice.act; toast.gone(); act() } }
        Btn { visible: !!toast.notice && !!toast.notice.second; kind: "dark"; text: toast.notice && toast.notice.second || ""; onClicked: toast.notice.secondAct() }
        Rectangle { width: 44; height: 44; radius: 22; color: closeArea.containsMouse ? "#1a000000" : "transparent"; Glyph { anchors.centerIn: parent; name: "close"; size: 16; color: Theme.ink } MouseArea { id: closeArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: toast.gone() } }
    }
}
