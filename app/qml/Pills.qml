import QtQuick

/* A few options side by side. options: [[value, text]] */
Row {
    id: pills
    property var options: []
    property var value
    signal chosen(var value)
    spacing: 8
    Repeater { model: pills.options; Btn { required property var modelData; weight: Font.Medium; kind: modelData[0] === pills.value ? "solid" : "soft"; text: modelData[1]; onClicked: pills.chosen(modelData[0]) } }
}
