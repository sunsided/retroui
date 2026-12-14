Begin Form BudgetForm
  Caption = "Household Budget"
  Height = 412
  Width = 560
  Begin Menu FileMenu
    Caption = "&File"
    Begin Menu NewItem
      Caption = "&New..."
    End
    Begin Menu SaveItem
      Caption = "&Save"
    End
    Begin Menu FileLine
      Caption = "-"
    End
    Begin Menu ExitItem
      Caption = "E&xit"
    End
  End
  Begin Menu EntryMenu
    Caption = "&Entry"
    Begin Menu AddItem1
      Caption = "&Add..."
    End
    Begin Menu EditItem
      Caption = "&Edit..."
    End
    Begin Menu RemoveItem1
      Caption = "&Remove..."
    End
  End
  Begin Menu ViewMenu
    Caption = "&View"
    Begin Menu CategoryItem
      Caption = "Spending by &Category"
      Checked = True
    End
    Begin Menu MonthItem
      Caption = "Last &Months"
    End
  End
  Begin Menu HelpMenu
    Caption = "&Help"
    Begin Menu AboutItem
      Caption = "&About Household Budget..."
    End
  End
  Begin Label FilterLabel
    Caption = "Category:"
    Left = 10
    Top = 13
    Width = 64
  End
  Begin ComboBox Filter
    Left = 76
    Style = 2
    Top = 10
    Width = 124
  End
  Begin Label FindLabel
    Caption = "Note contains:"
    Left = 214
    Top = 13
    Width = 96
  End
  Begin TextBox FindText
    Left = 312
    Top = 10
    Width = 136
  End
  Begin CommandButton Header
    Caption = "Day"
    Height = 22
    Index = 0
    Left = 10
    Top = 40
    Width = 84
  End
  Begin CommandButton Header
    Caption = "Category"
    Height = 22
    Index = 1
    Left = 94
    Top = 40
    Width = 84
  End
  Begin CommandButton Header
    Caption = "Note"
    Height = 22
    Index = 2
    Left = 178
    Top = 40
    Width = 166
  End
  Begin CommandButton Header
    Caption = "Amount"
    Height = 22
    Index = 3
    Left = 344
    Top = 40
    Width = 86
  End
  Begin Label Cell
    Index = 0
    Left = 10
    Top = 64
  End
  Begin VScrollBar TableScroll
    Height = 182
    LargeChange = 9
    Left = 431
    Max = 0
    Top = 62
  End
  Begin CommandButton AddButton
    Caption = "Add..."
    Left = 460
    Top = 40
    Width = 90
  End
  Begin CommandButton EditButton
    Caption = "Edit..."
    Left = 460
    Top = 72
    Width = 90
  End
  Begin CommandButton RemoveButton
    Caption = "Remove..."
    Left = 460
    Top = 104
    Width = 90
  End
  Begin Label BalanceLabel
    Alignment = 1
    Height = 64
    Left = 460
    Top = 180
    Width = 90
  End
  Begin PictureBox Chart
    Height = 130
    Left = 10
    Top = 254
    Width = 438
  End
  Begin Label LimitLabel
    Height = 50
    Left = 460
    Top = 254
    Width = 90
  End
  Begin HScrollBar LimitScroll
    LargeChange = 10
    Left = 460
    Max = 100
    Top = 308
    Value = 20
    Width = 90
  End
  Begin Label Status
    ForeColor = &H808080&
    Left = 10
    Top = 390
    Width = 438
  End
  Begin Timer StatusTimer
    Enabled = False
    Interval = 3000
    Left = 500
    Top = 340
  End
End
' An example of Basic Workshop: press F5 to run it.
' This form shows a table, a chart and a menu. "EntryForm" asks for a single entry, and the module
' "Ledger" keeps all of them, sorts them and stores them in a file.
Option Explicit

' The table shows this many entries at once, and has four labels for each of them.
Const ROWS = 10
Const COLUMNS = 4

' The number of the entry that is selected, or 0.
Dim Selected As Integer

Sub Form_Load ()
  Dim i As Integer
  PrepareLedger
  MakeTable

  Filter.AddItem "All"
  For i = 1 To CATEGORIES
    Filter.AddItem CategoryNames(i)
  Next
  Filter.ListIndex = 0

  If Not LoadLedger() Then
    If MsgBox("There is no budget yet. Begin with an example?", 4, Caption) = 6 Then AddSamples
  End If
  ShowLimit
  ShowLedger
End Sub

' Changes that are not saved would be lost. With "Cancel" the window stays.
Sub Form_Unload (Cancel As Integer)
  Cancel = Not MayForget()
End Sub

' Asks whether to save the changes. Returns False if the user wants to go on with this budget.
Function MayForget () As Integer
  MayForget = True
  If Not IsChanged Then Exit Function

  Select Case MsgBox("Save the changes?", 3, Caption)
    Case 6: MayForget = SaveLedger()
    Case 2: MayForget = False
  End Select
End Function

' Makes the labels of the table. Only the first one was designed, the others are like it.
Sub MakeTable ()
  Dim i As Integer, Column As Integer
  For i = 0 To ROWS * COLUMNS - 1
    If i > 0 Then Load Cell(i)
    Column = i Mod COLUMNS
    Cell(i).Left = Header(Column).Left + 4
    Cell(i).Top = 64 + 18 * (i \ COLUMNS)
    Cell(i).Width = Header(Column).Width
    If Column = 3 Then
      Cell(i).Alignment = 1
      Cell(i).Width = Header(Column).Width - 8
    End If
    Cell(i).Visible = True
  Next
End Sub

' Shows everything again after the entries or the filter have changed.
Sub ShowLedger ()
  Dim Hidden As Integer, i As Integer, IsShown As Integer
  SelectEntries Filter.ListIndex, FindText
  ' Nobody should remove an entry that is not in the table.
  For i = 1 To ViewCount
    If View(i) = Selected Then IsShown = True
  Next
  If Not IsShown Then Selected = 0

  Hidden = ViewCount - ROWS
  If Hidden < 0 Then Hidden = 0
  TableScroll.Max = Hidden
  ShowTable
  ShowBalance
  ShowChart
End Sub

Sub ShowTable ()
  Dim Row As Integer, Column As Integer, Place As Integer, Number As Integer
  For Row = 0 To ROWS - 1
    Place = TableScroll + Row + 1
    Number = 0
    If Place <= ViewCount Then Number = View(Place)
    For Column = 0 To COLUMNS - 1
      ShowCell Row * COLUMNS + Column, Column, Number, Number = Selected
    Next
  Next
  ShowHeaders
  EditButton.Enabled = Selected > 0
  RemoveButton.Enabled = Selected > 0
  EditItem.Enabled = Selected > 0
  RemoveItem1.Enabled = Selected > 0
End Sub

' Shows one property of the entry with this number, or nothing if that is 0.
Sub ShowCell (Index As Integer, Column As Integer, Number As Integer, IsSelected As Integer)
  Dim Shown As String, Ink As Long
  If Number > 0 Then
    Select Case Column
      Case 0: Shown = Entries(Number).Day
      Case 1: Shown = CategoryNames(Entries(Number).Category)
      Case 2: Shown = Entries(Number).Note
      Case 3: Shown = Money$(Entries(Number).Amount)
    End Select
    If Column = 3 And Entries(Number).Amount < 0 Then Ink = RGB(160, 0, 0)
  End If

  Cell(Index) = Shown
  Cell(Index).BackColor = QBColor(15)
  Cell(Index).ForeColor = Ink
  If IsSelected And Number > 0 Then
    Cell(Index).BackColor = RGB(0, 0, 128)
    Cell(Index).ForeColor = QBColor(15)
  End If
End Sub

' The column that decides about the order has a sign.
Sub ShowHeaders ()
  Dim i As Integer, Sign As String
  For i = 0 To COLUMNS - 1
    Sign = ""
    If i = SortColumn Then Sign = " +"
    If i = SortColumn And IsDescending Then Sign = " -"
    Select Case i
      Case 0: Header(i).Caption = "Day" & Sign
      Case 1: Header(i).Caption = "Category" & Sign
      Case 2: Header(i).Caption = "Note" & Sign
      Case 3: Header(i).Caption = "Amount" & Sign
    End Select
  Next
End Sub

Sub ShowBalance ()
  Dim i As Integer, Sum As Double
  For i = 1 To ViewCount
    Sum = Sum + Entries(View(i)).Amount
  Next
  BalanceLabel = "Entries: " & ViewCount & Chr$(10) & "Balance:" & Chr$(10) & Money$(Sum)
End Sub

Sub ShowLimit ()
  LimitScroll = SpendingLimit / 100
  LimitLabel = "Limit for a month:" & Chr$(10) & Money$(SpendingLimit)
End Sub

Sub ShowChart ()
  Chart.Cls
  If MonthItem.Checked Then ShowMonths Else ShowCategories
End Sub

' A bar for what was spent in each category.
Sub ShowCategories ()
  Dim Sums(1 To CATEGORIES) As Double, Largest As Double
  Dim i As Integer, Number As Integer, Top1 As Single, Length As Single
  For i = 1 To ViewCount
    Number = View(i)
    If Entries(Number).Amount < 0 Then
      Sums(Entries(Number).Category) = Sums(Entries(Number).Category) - Entries(Number).Amount
    End If
  Next
  Largest = 1
  For i = 1 To CATEGORIES
    If Sums(i) > Largest Then Largest = Sums(i)
  Next

  For i = 1 To CATEGORIES
    Top1 = 6 + (i - 1) * 20
    Length = Sums(i) / Largest * 250
    PrintAt 8, Top1, CategoryNames(i)
    If Length >= 1 Then Chart.Line (84, Top1)-(84 + Length, Top1 + 14), QBColor(i), BF
    PrintAt 92 + Length, Top1, Money$(Sums(i))
  Next
End Sub

' Two bars for each of the last months: what came in, and what was spent. A line shows the limit.
Sub ShowMonths ()
  Const MONTHS = 6
  Dim Names(1 To MONTHS) As String, Earned(1 To MONTHS) As Double, Spent(1 To MONTHS) As Double
  Dim i As Integer, j As Integer, Largest As Double, Left1 As Single, Height1 As Single

  ' Go back from the last month with an entry.
  Names(MONTHS) = LastMonth$()
  For i = MONTHS - 1 To 1 Step -1
    Names(i) = MonthBefore$(Names(i + 1))
  Next
  For i = 1 To ViewCount
    For j = 1 To MONTHS
      If Left$(Entries(View(i)).Day, 7) = Names(j) Then
        If Entries(View(i)).Amount > 0 Then
          Earned(j) = Earned(j) + Entries(View(i)).Amount
        Else
          Spent(j) = Spent(j) - Entries(View(i)).Amount
        End If
      End If
    Next
  Next

  Largest = SpendingLimit + 1
  For i = 1 To MONTHS
    If Earned(i) > Largest Then Largest = Earned(i)
    If Spent(i) > Largest Then Largest = Spent(i)
  Next
  For i = 1 To MONTHS
    Left1 = 12 + (i - 1) * 70
    Height1 = Earned(i) / Largest * 96
    Chart.Line (Left1, 104 - Height1)-(Left1 + 22, 104), RGB(0, 128, 0), BF
    Height1 = Spent(i) / Largest * 96
    If Spent(i) > SpendingLimit Then
      Chart.Line (Left1 + 24, 104 - Height1)-(Left1 + 46, 104), RGB(255, 0, 0), BF
    Else
      Chart.Line (Left1 + 24, 104 - Height1)-(Left1 + 46, 104), RGB(0, 0, 160), BF
    End If
    PrintAt Left1, 108, Names(i)
  Next
  Height1 = 104 - SpendingLimit / Largest * 96
  Chart.Line (4, Height1)-(430, Height1), RGB(255, 0, 0)
End Sub

Sub PrintAt (X As Single, Y As Single, Words As String)
  Chart.CurrentX = X
  Chart.CurrentY = Y
  Chart.Print Words;
End Sub

' A message at the bottom that goes away after a while.
Sub Tell (Message As String)
  Status = Message
  StatusTimer.Enabled = False
  StatusTimer.Enabled = True
End Sub

Sub StatusTimer_Timer ()
  Status = ""
  StatusTimer.Enabled = False
End Sub

Sub Filter_Click ()
  ShowLedger
End Sub

Sub FindText_Change ()
  ShowLedger
End Sub

Sub TableScroll_Change ()
  ShowTable
End Sub

Sub LimitScroll_Change ()
  If LimitScroll * 100 = SpendingLimit Then Exit Sub
  SpendingLimit = LimitScroll * 100
  IsChanged = True
  ShowLimit
  ShowChart
End Sub

' The same column once more turns the order around.
Sub Header_Click (Index As Integer)
  If Index = SortColumn Then IsDescending = Not IsDescending Else IsDescending = False
  SortColumn = Index
  ShowLedger
End Sub

Sub Cell_Click (Index As Integer)
  Dim Place As Integer
  Place = TableScroll + Index \ COLUMNS + 1
  Selected = 0
  If Place <= ViewCount Then Selected = View(Place)
  ShowTable
End Sub

Sub Cell_DblClick (Index As Integer)
  Cell_Click Index
  EditButton_Click
End Sub

Sub AddButton_Click ()
  Draft.Day = Today$()
  Draft.Category = 2
  Draft.Note = ""
  Draft.Amount = 0
  If Not AskEntry("Add Entry") Then Exit Sub

  AddEntry Draft
  Selected = EntryCount
  ShowLedger
  Tell "The entry was added."
End Sub

Sub EditButton_Click ()
  If Selected = 0 Then Exit Sub
  Draft = Entries(Selected)
  If Not AskEntry("Edit Entry") Then Exit Sub

  Entries(Selected) = Draft
  IsChanged = True
  ShowLedger
  Tell "The entry was changed."
End Sub

Sub RemoveButton_Click ()
  Dim Question As String
  If Selected = 0 Then Exit Sub
  Question = "Remove """ & Entries(Selected).Note & """ of " & Entries(Selected).Day & "?"
  If MsgBox(Question, 4, "Remove Entry") <> 6 Then Exit Sub

  RemoveEntry Selected
  Selected = 0
  ShowLedger
  Tell "The entry was removed."
End Sub

' Shows the dialog for "Draft". Returns whether the user has confirmed it.
Function AskEntry (Title As String) As Integer
  EntryForm.Caption = Title
  EntryForm.Show 1
  AskEntry = IsConfirmed
End Function

Sub NewItem_Click ()
  If Not MayForget() Then Exit Sub
  PrepareLedger
  ' The file still has the old entries.
  IsChanged = True
  Selected = 0
  ShowLimit
  ShowLedger
End Sub

Sub SaveItem_Click ()
  If SaveLedger() Then Tell "The budget was saved."
End Sub

Sub ExitItem_Click ()
  Unload BudgetForm
End Sub

Sub AddItem1_Click ()
  AddButton_Click
End Sub

Sub EditItem_Click ()
  EditButton_Click
End Sub

Sub RemoveItem1_Click ()
  RemoveButton_Click
End Sub

Sub CategoryItem_Click ()
  CategoryItem.Checked = True
  MonthItem.Checked = False
  ShowChart
End Sub

Sub MonthItem_Click ()
  CategoryItem.Checked = False
  MonthItem.Checked = True
  ShowChart
End Sub

Sub AboutItem_Click ()
  MsgBox "Keeps " & EntryCount & " entries in the file " & FILE_NAME & ".", 64, Caption
End Sub

Begin Form EntryForm
  BorderStyle = 3
  Caption = "Entry"
  Height = 190
  Width = 300
  Begin Label DayLabel
    Caption = "Day:"
    Left = 10
    Top = 13
    Width = 70
  End
  Begin Label CategoryLabel
    Caption = "Category:"
    Left = 10
    Top = 43
    Width = 70
  End
  Begin Label NoteLabel
    Caption = "Note:"
    Left = 10
    Top = 73
    Width = 70
  End
  Begin Label AmountLabel
    Caption = "Amount:"
    Left = 10
    Top = 103
    Width = 70
  End
  Begin TextBox DayText
    Left = 84
    Top = 10
    Width = 100
  End
  Begin ComboBox CategoryBox
    Left = 84
    Style = 2
    Top = 40
  End
  Begin TextBox NoteText
    Left = 84
    Top = 70
    Width = 206
  End
  Begin TextBox AmountText
    Left = 84
    Top = 100
    Width = 100
  End
  Begin OptionButton SpentOption
    Caption = "Spent"
    Left = 84
    Top = 128
    Value = -1
    Width = 70
  End
  Begin OptionButton EarnedOption
    Caption = "Earned"
    Left = 160
    Top = 128
    Width = 80
  End
  Begin CommandButton OkButton
    Caption = "OK"
    Left = 84
    Top = 156
  End
  Begin CommandButton CancelButton
    Caption = "Cancel"
    Left = 172
    Top = 156
  End
End
' Asks for a single entry, which is "Draft" in the module. The form is new each time it loads.
Option Explicit

Sub Form_Load ()
  Dim i As Integer
  For i = 1 To CATEGORIES
    CategoryBox.AddItem CategoryNames(i)
  Next

  DayText = Draft.Day
  CategoryBox.ListIndex = Draft.Category - 1
  NoteText = Draft.Note
  If Draft.Amount <> 0 Then AmountText = Format$(Abs(Draft.Amount), "0.00")
  If Draft.Amount > 0 Then EarnedOption = True
  IsConfirmed = False
End Sub

Sub OkButton_Click ()
  If Not IsDay(DayText) Then
    MsgBox "The day has to look like " & Today$() & ".", 48, Caption
    Exit Sub
  End If
  If ToAmount(AmountText) <= 0 Then
    MsgBox "The amount has to be a number above 0, like 12.50.", 48, Caption
    Exit Sub
  End If

  Draft.Day = DayText
  Draft.Category = CategoryBox.ListIndex + 1
  Draft.Note = WithoutQuotes$(Trim$(NoteText))
  Draft.Amount = ToAmount(AmountText)
  If SpentOption Then Draft.Amount = -Draft.Amount
  IsConfirmed = True
  Unload EntryForm
End Sub

Sub CancelButton_Click ()
  Unload EntryForm
End Sub

' Enter and Escape do the same as the buttons.
Sub Form_KeyPress (KeyAscii As Integer)
  If KeyAscii = 13 Then OkButton_Click
  If KeyAscii = 27 Then CancelButton_Click
End Sub

Begin Module Ledger
End
' Everything about the entries, without any window.
Option Explicit

Global Const CATEGORIES = 6
Global Const FILE_NAME = "budget.txt"
' Only there while the budget is saved.
Const TRIAL_NAME = "budget.tmp"
' The first line of the file. Others are no budgets.
Const MARK = "Household Budget 1"

Type Entry
  ' Like 1992-04-06, so that the order of texts is that of time.
  Day As String
  Category As Integer
  Note As String
  ' Below 0 if it was spent.
  Amount As Double
End Type

Global CategoryNames(1 To CATEGORIES) As String
' All entries. There may be more room than entries.
Global Entries() As Entry
Global EntryCount As Integer
' The numbers of the entries in the table, in their order.
Global View() As Integer
Global ViewCount As Integer
Global SortColumn As Integer
Global IsDescending As Integer
' What may be spent in a month.
Global SpendingLimit As Double
Global IsChanged As Integer
' What the dialog works on, and whether the user has confirmed it.
Global Draft As Entry
Global IsConfirmed As Integer

' Begins without any entry.
Sub PrepareLedger ()
  CategoryNames(1) = "Income"
  CategoryNames(2) = "Food"
  CategoryNames(3) = "Home"
  CategoryNames(4) = "Travel"
  CategoryNames(5) = "Leisure"
  CategoryNames(6) = "Other"
  ReDim Entries(1 To 8)
  ReDim View(1 To 8)
  EntryCount = 0
  ViewCount = 0
  SpendingLimit = 2000
  IsChanged = False
End Sub

Sub AddEntry (Added As Entry)
  ' Twice the room each time, so that this does not happen often.
  If EntryCount = UBound(Entries) Then
    ReDim Preserve Entries(1 To 2 * EntryCount)
    ReDim Preserve View(1 To 2 * EntryCount)
  End If
  EntryCount = EntryCount + 1
  Entries(EntryCount) = Added
  IsChanged = True
End Sub

Sub RemoveEntry (ByVal Number As Integer)
  For Number = Number To EntryCount - 1
    Entries(Number) = Entries(Number + 1)
  Next
  EntryCount = EntryCount - 1
  IsChanged = True
End Sub

' Puts the entries of a category, or all for 0, whose note contains a text into "View", and sorts them.
Sub SelectEntries (Category As Integer, Wanted As String)
  Dim i As Integer, Fits As Integer
  ViewCount = 0
  For i = 1 To EntryCount
    Fits = Category = 0 Or Entries(i).Category = Category
    If Wanted <> "" Then Fits = Fits And InStr(LCase$(Entries(i).Note), LCase$(Wanted)) > 0
    If Fits Then
      ViewCount = ViewCount + 1
      View(ViewCount) = i
    End If
  Next
  SortView 1, ViewCount
End Sub

' Sorts a part of "View": smaller ones to the left, larger ones to the right, then both parts alone.
Sub SortView (ByVal First As Integer, ByVal Last As Integer)
  Dim Left1 As Integer, Right1 As Integer, Middle As Integer, Other As Integer
  If First >= Last Then Exit Sub
  Left1 = First
  Right1 = Last
  Middle = View((First + Last) \ 2)

  Do
    While Comes(View(Left1), Middle): Left1 = Left1 + 1: Wend
    While Comes(Middle, View(Right1)): Right1 = Right1 - 1: Wend
    If Left1 <= Right1 Then
      Other = View(Left1)
      View(Left1) = View(Right1)
      View(Right1) = Other
      Left1 = Left1 + 1
      Right1 = Right1 - 1
    End If
  Loop While Left1 <= Right1

  SortView First, Right1
  SortView Left1, Last
End Sub

' Whether one entry comes before another one. Equal ones stay in the order in which they were added.
Function Comes (ByVal One As Integer, ByVal Other As Integer) As Integer
  Dim Order As Integer
  Select Case SortColumn
    Case 0: Order = Compare(Entries(One).Day, Entries(Other).Day)
    Case 1: Order = Sgn(Entries(One).Category - Entries(Other).Category)
    Case 2: Order = Compare(LCase$(Entries(One).Note), LCase$(Entries(Other).Note))
    Case 3: Order = Sgn(Entries(One).Amount - Entries(Other).Amount)
  End Select
  If IsDescending Then Order = -Order
  If Order = 0 Then Order = Sgn(One - Other)
  Comes = Order < 0
End Function

Function Compare (One As String, Other As String) As Integer
  If One < Other Then Compare = -1
  If One > Other Then Compare = 1
End Function

' Writes the file. Returns whether that was possible. A file that cannot be finished would replace the
' old one by a part, so another one shows first whether there is enough room.
Function SaveLedger () As Integer
  On Error GoTo Failed
  WriteLedger TRIAL_NAME
  WriteLedger FILE_NAME
  Kill TRIAL_NAME
  IsChanged = False
  SaveLedger = True
  Exit Function

Failed:
  MsgBox "The budget cannot be saved: " & Error$ & ".", 48, "Household Budget"
  ' Another try needs the file again.
  Close
  Exit Function
End Function

Sub WriteLedger (FileName As String)
  Dim File As Integer, i As Integer
  File = FreeFile
  Open FileName For Output As #File
  Write #File, MARK, SpendingLimit
  For i = 1 To EntryCount
    Write #File, Entries(i).Day, Entries(i).Category, Entries(i).Note, Entries(i).Amount
  Next
  Close #File
End Sub

' Reads the file. Returns False if there is none.
Function LoadLedger () As Integer
  Dim File As Integer, Title As String, Read As Entry
  On Error GoTo Failed
  File = FreeFile
  Open FILE_NAME For Input As #File
  LoadLedger = True
  Input #File, Title, SpendingLimit
  ' The number is that of "Bad file mode".
  If Title <> MARK Or SpendingLimit < 0 Or SpendingLimit > 10000 Then Error 54

  Do Until EOF(File)
    Input #File, Read.Day, Read.Category, Read.Note, Read.Amount
    If Not IsDay(Read.Day) Or Read.Category < 1 Or Read.Category > CATEGORIES Then Error 54
    AddEntry Read
  Loop
  Close #File
  IsChanged = False
  Exit Function

Failed:
  ' 53 is "File not found", so this is the first time.
  If Err <> 53 Then
    MsgBox "The budget cannot be read: " & Error$ & ".", 48, "Household Budget"
    Close #File
    PrepareLedger
  End If
  Exit Function
End Function

' The last three months of somebody.
Sub AddSamples ()
  Dim i As Integer, Month As String
  Month = Left$(Today$(), 7)
  For i = 1 To 3
    Month = MonthBefore$(Month)
    AddSample Month & "-01", 1, "Salary", 2400
    AddSample Month & "-02", 3, "Rent", -850
    AddSample Month & "-05", 2, "Groceries", -210.35 - 12.5 * i
    AddSample Month & "-09", 4, "Train ticket", -49
    AddSample Month & "-14", 5, "Cinema", -11.5 * i
    AddSample Month & "-19", 2, "Groceries", -187.2 + 9.25 * i
    AddSample Month & "-23", 6, "Present", -15 * i
  Next
  AddSample Month & "-27", 3, "Washing machine", -599
End Sub

Sub AddSample (Day As String, Category As Integer, Note As String, Amount As Double)
  Draft.Day = Day
  Draft.Category = Category
  Draft.Note = Note
  Draft.Amount = Amount
  AddEntry Draft
End Sub

' The month of the last entry in the table, like 1992-04, or the current one.
Function LastMonth$ ()
  Dim i As Integer, Last As String
  For i = 1 To ViewCount
    If Entries(View(i)).Day > Last Then Last = Entries(View(i)).Day
  Next
  If Last = "" Then Last = Today$()
  LastMonth$ = Left$(Last, 7)
End Function

Function MonthBefore$ (Month As String)
  Dim Year As Integer, Number As Integer
  Year = Val(Left$(Month, 4))
  Number = Val(Right$(Month, 2)) - 1
  If Number = 0 Then
    Number = 12
    Year = Year - 1
  End If
  MonthBefore$ = Format$(Year, "0000") & "-" & Format$(Number, "00")
End Function

' "Date$" begins with the month.
Function Today$ ()
  Today$ = Right$(Date$, 4) & "-" & Left$(Date$, 5)
End Function

' Whether a text is a day that exists, like 1992-02-29.
Function IsDay (Text1 As String) As Integer
  Dim i As Integer, Letter As String, Year As Integer, Month As Integer, Days As Integer
  If Len(Text1) <> 10 Then Exit Function
  For i = 1 To 10
    Letter = Mid$(Text1, i, 1)
    If i = 5 Or i = 8 Then
      If Letter <> "-" Then Exit Function
    ElseIf Letter < "0" Or Letter > "9" Then
      Exit Function
    End If
  Next

  Year = Val(Left$(Text1, 4))
  Month = Val(Mid$(Text1, 6, 2))
  Select Case Month
    Case 4, 6, 9, 11: Days = 30
    Case 2: Days = 28
    Case 1 To 12: Days = 31
    Case Else: Exit Function
  End Select
  If Month = 2 And Year Mod 4 = 0 And (Year Mod 100 <> 0 Or Year Mod 400 = 0) Then Days = 29
  i = Val(Right$(Text1, 2))
  IsDay = i >= 1 And i <= Days
End Function

' The number in a text, with a point or a comma, or 0 if it is none.
Function ToAmount (ByVal Text1 As String) As Double
  Dim i As Integer, Points As Integer
  Text1 = Trim$(Text1)
  For i = 1 To Len(Text1)
    Select Case Mid$(Text1, i, 1)
      Case "0" To "9"
      Case ".", ","
        Mid$(Text1, i, 1) = "."
        Points = Points + 1
      Case Else: Exit Function
    End Select
  Next
  If Points <= 1 And Len(Text1) < 12 Then ToAmount = Val(Text1)
End Function

' "Write #" puts texts into quotes, so a quote inside of one would end it too early.
Function WithoutQuotes$ (ByVal Text1 As String)
  Dim i As Integer
  For i = 1 To Len(Text1)
    If Mid$(Text1, i, 1) = Chr$(34) Then Mid$(Text1, i, 1) = "'"
  Next
  WithoutQuotes$ = Text1
End Function

Function Money$ (Amount As Double)
  Money$ = Format$(Amount, "#,##0.00")
End Function
