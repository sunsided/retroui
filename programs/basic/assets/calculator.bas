Begin Form Form1
  Caption = "Calculator"
  Height = 172
  Width = 380
  Begin Menu OptionsMenu
    Caption = "&Options"
    Begin Menu PercentItem
      Caption = "Add &Percent..."
    End
    Begin Menu ForgetItem
      Caption = "Clear &History..."
    End
  End
  Begin Menu HelpMenu
    Caption = "&Help"
    Begin Menu AboutItem
      Caption = "&About Calculator..."
    End
  End
  Begin Label Display
    Alignment = 1
    BorderStyle = 1
    Caption = "0"
    Height = 20
    Left = 10
    Top = 10
    Width = 148
  End
  Begin CommandButton Digit
    Caption = "0"
    Index = 0
    Left = 10
    Top = 136
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "1"
    Index = 1
    Left = 10
    Top = 104
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "2"
    Index = 2
    Left = 48
    Top = 104
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "3"
    Index = 3
    Left = 86
    Top = 104
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "4"
    Index = 4
    Left = 10
    Top = 72
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "5"
    Index = 5
    Left = 48
    Top = 72
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "6"
    Index = 6
    Left = 86
    Top = 72
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "7"
    Index = 7
    Left = 10
    Top = 40
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "8"
    Index = 8
    Left = 48
    Top = 40
    Width = 34
  End
  Begin CommandButton Digit
    Caption = "9"
    Index = 9
    Left = 86
    Top = 40
    Width = 34
  End
  Begin CommandButton Operation
    Caption = "/"
    Index = 0
    Left = 124
    Top = 40
    Width = 34
  End
  Begin CommandButton Operation
    Caption = "*"
    Index = 1
    Left = 124
    Top = 72
    Width = 34
  End
  Begin CommandButton Operation
    Caption = "-"
    Index = 2
    Left = 124
    Top = 104
    Width = 34
  End
  Begin CommandButton Operation
    Caption = "+"
    Index = 3
    Left = 124
    Top = 136
    Width = 34
  End
  Begin CommandButton Point
    Caption = "."
    Left = 48
    Top = 136
    Width = 34
  End
  Begin CommandButton Equals
    Caption = "="
    Left = 86
    Top = 136
    Width = 34
  End
  Begin CommandButton ClearButton
    Caption = "Clear"
    Left = 170
    Top = 136
    Width = 200
  End
  Begin ListBox History
    Height = 120
    Left = 170
    Top = 10
    Width = 200
  End
End
' An example of Basic Workshop: press F5 to run it.
' The digits and the operations are control arrays, so one procedure is enough for each.
Option Explicit

' The result so far, and the operation that waits for another number.
Dim Total As Double
Dim Pending As String
' Whether the next digit begins another number.
Dim IsNew As Integer

Sub Form_Load ()
  ClearButton_Click
End Sub

' The keyboard does the same as the buttons.
Sub Form_KeyPress (KeyAscii As Integer)
  Select Case Chr$(KeyAscii)
    Case "0" To "9": Digit_Click KeyAscii - Asc("0")
    Case "/": Operation_Click 0
    Case "*": Operation_Click 1
    Case "-": Operation_Click 2
    Case "+": Operation_Click 3
    Case ".": Point_Click
    Case "=": Equals_Click
  End Select
End Sub

Sub Digit_Click (Index As Integer)
  If IsNew Or Display = "0" Then Display = ""
  IsNew = False
  If Len(Display) < 15 Then Display = Display & Index
End Sub

Sub Point_Click ()
  If IsNew Then Display = "0"
  IsNew = False
  If InStr(Display, ".") = 0 Then Display = Display & "."
End Sub

Sub Operation_Click (Index As Integer)
  ' Without another number, only the operation changes.
  If Not IsNew Then Calculate
  Pending = Operation(Index).Caption
End Sub

Sub Equals_Click ()
  Calculate
End Sub

Sub ClearButton_Click ()
  Total = 0
  Pending = ""
  Display = "0"
  IsNew = True
End Sub

' Carries out the operation that waits.
Sub Calculate ()
  Dim Number As Double, Before As Double
  On Error GoTo Failed

  Number = Val(Display)
  Before = Total
  Select Case Pending
    Case "+": Total = Total + Number
    Case "-": Total = Total - Number
    Case "*": Total = Total * Number
    Case "/": Total = Total / Number
    Case Else: Total = Number
  End Select
  If Pending <> "" Then
    History.AddItem Before & " " & Pending & " " & Number & " = " & Total
  End If

  ShowTotal
  Exit Sub

Failed:
  MsgBox Error$ & ".", 48, "Calculator"
  ClearButton_Click
End Sub

Sub ShowTotal ()
  Display = "" & Total
  Pending = ""
  IsNew = True
End Sub

Sub PercentItem_Click ()
  Dim Percent As String
  Percent = InputBox$("How many percent?", "Add Percent", "19")
  ' It is empty after "Cancel".
  If Percent = "" Then Exit Sub

  Total = Val(Display) * (1 + Val(Percent) / 100)
  ShowTotal
End Sub

Sub ForgetItem_Click ()
  ' 4 asks with "Yes" and "No", and 6 is "Yes".
  If MsgBox("Clear the history?", 4, "Calculator") = 6 Then History.Clear
End Sub

Sub AboutItem_Click ()
  MsgBox "Made with Basic Workshop.", 64, "About Calculator"
End Sub
