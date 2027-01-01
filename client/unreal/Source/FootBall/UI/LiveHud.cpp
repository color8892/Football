#include "UI/LiveHud.h"

#include "Fonts/FontMeasure.h"
#include "Framework/Application/SlateApplication.h"
#include "Rendering/DrawElements.h"
#include "Rendering/SlateRenderer.h"
#include "Misc/Paths.h"
#include "Sim/SimState.h"
#include "UI/Style.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/SLeafWidget.h"
#include "Widgets/SOverlay.h"

using namespace FootBallStyle;

/** Points from the edge of the picture to a player outside it. */
class SEdgePin : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SEdgePin) {}
	SLATE_END_ARGS()

	void Construct(const FArguments&) { SetVisibility(EVisibility::HitTestInvisible); }

	void Set(const FootBallNotes::FGuide& In)
	{
		Guide = In;
		Invalidate(EInvalidateWidgetReason::Paint);
	}

	virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D::ZeroVector; }

	virtual int32 OnPaint(const FPaintArgs&, const FGeometry& Area, const FSlateRect&, FSlateWindowElementList& Out,
		int32 Layer, const FWidgetStyle&, bool) const override
	{
		if (!Guide.bPin)
		{
			return Layer;
		}
		const FVector2D Size = Area.GetLocalSize();
		const FVector2D Offset(Guide.Pin.X * Size.X * 0.5, -Guide.Pin.Y * Size.Y * 0.5);
		const FVector2D At = Size * 0.5 + Offset;
		const FVector2D Toward = Offset.GetSafeNormal();
		const FVector2D Side(-Toward.Y, Toward.X);
		static const FSlateRoundedBoxBrush Disc(Ink, 16.f * Unit, Lime, 2.f * Unit);
		const auto Square = [&](const FVector2D& Extent)
		{
			return Area.ToPaintGeometry(Extent, FSlateLayoutTransform(At - Extent * 0.5));
		};
		FSlateDrawElement::MakeBox(Out, Layer, Square(FVector2D(32. * Unit)), &Disc, ESlateDrawEffect::None, FLinearColor::White);
		const auto Point = [&](double Ahead, double Across)
		{
			return FVector2f(At + (Toward * Ahead + Side * Across) * Unit);
		};
		FSlateDrawElement::MakeLines(Out, Layer + 1, Area.ToPaintGeometry(),
			TArray<FVector2f>{Point(19, -6), Point(26, 0), Point(19, 6)}, ESlateDrawEffect::None, Lime, true, 3.f * Unit);
		const FString Number = FString::FromInt(Guide.Number);
		const FSlateFontInfo Face = Font(14);
		const FVector2D Extent(FSlateApplication::Get().GetRenderer()->GetFontMeasureService()->Measure(Number, Face));
		FSlateDrawElement::MakeText(Out, Layer + 1, Square(Extent), Number, Face, ESlateDrawEffect::None, Lime);
		return Layer + 1;
	}

private:
	FootBallNotes::FGuide Guide;
};

void SLiveHud::Construct(const FArguments& Args)
{
	Pause = Args._OnPause;
	Resume = Args._OnResume;
	Restart = Args._OnRestart;
	Leave = Args._OnLeave;
	SetVisibility(EVisibility::SelfHitTestInvisible);
	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()[SAssignNew(Pin, SEdgePin)]
		+ SOverlay::Slot()[SAssignNew(Strip, SConstraintCanvas).Visibility(EVisibility::SelfHitTestInvisible)]
		+ SOverlay::Slot()[SAssignNew(Modal, SBox).Visibility(EVisibility::Collapsed)]
	];
	const FVector2D TopRight(1., 0.), BottomLeft(0., 1.), BottomRight(1., 1.);
	TSharedPtr<SConstraintCanvas> In;

	TSharedPtr<SWidget> Item = Panel(Ink, In);
	See(Item, true);
	Put(*Strip, Item.ToSharedRef(), 24, 20, 282, 40);
	Progress = Bar(*In, FMargin(8, 38, 266, 2), FSlateColor(Lime));
	Clock = Words(*In, FString(), FMargin(0, 0, 80, 40), 18, Lime);
	Bar(*In, FMargin(80, 8, 4, 24), FSlateColor(Blue));
	Words(*In, TEXT("藍隊"), FMargin(84, 0, 56, 40), 16);
	Score = Words(*In, FString(), FMargin(140, 0, 66, 40), 18);
	Words(*In, TEXT("紅隊"), FMargin(206, 0, 56, 40), 16);
	Bar(*In, FMargin(262, 8, 4, 24), FSlateColor(Red));

	Notice = Panel(Lime, In);
	See(Notice, false);
	Put(*Strip, Notice.ToSharedRef(), 24, 65, 170, 29);
	Headline = Words(*In, FString(), FMargin(0, 0, 170, 29), 14, Dark);

	Put(*Strip, SNew(SButton).ButtonStyle(FCoreStyle::Get(), "NoBorder").IsFocusable(false).ContentPadding(0.f)
		.OnClicked_Lambda([this] { Pause.ExecuteIfBound(); return FReply::Handled(); })
		[
			SNew(SBorder).BorderImage(Plate()).BorderBackgroundColor(Ink).HAlign(HAlign_Center).VAlign(VAlign_Center)
			[
				SNew(STextBlock).Text(FText::FromString(TEXT("暫停　P"))).Font(Font(15)).ColorAndOpacity(Paper)
			]
		], -140, 20, 116, 36, TopRight);

	Item = Panel(Ink, In);
	See(Item, true);
	Put(*Strip, Item.ToSharedRef(), 24, -82, 230, 60, BottomLeft);
	Bar(*In, FMargin(0, 10, 4, 40), FSlateColor(Blue));
	Selected = Words(*In, FString(), FMargin(10, 3, 106, 34), 17, SoftBlue);
	Possession = Words(*In, FString(), FMargin(120, 4, 102, 32), 14);
	Bar(*In, FMargin(16, 40, 198, 5), FSlateColor(Raised));
	Stamina = Bar(*In, FMargin(16, 40, 198, 5), TAttribute<FSlateColor>::CreateLambda([this] { return FSlateColor(StaminaColor); }));

	ChargePanel = Panel(Ink, In);
	See(ChargePanel, false);
	Put(*Strip, ChargePanel.ToSharedRef(), 24, -125, 230, 38, BottomLeft);
	Words(*In, TEXT("蓄力"), FMargin(8, 0, 46, 38), 14);
	Bar(*In, FMargin(60, 16, 154, 6), FSlateColor(Raised));
	ChargeFill = Bar(*In, FMargin(60, 16, 154, 6), FSlateColor(Amber));

	Item = Panel(Ink, In);
	See(Item, true);
	Put(*Strip, Item.ToSharedRef(), -496, -62, 472, 40, BottomRight);
	Attack = Words(*In, FString(), FMargin(0, 0, 92, 40), 15, Lime);
	Hint = Words(*In, FString(), FMargin(92, 0, 372, 40), 14);

	PlanPanel = Panel(Ink, In);
	See(PlanPanel, false);
	Put(*Strip, PlanPanel.ToSharedRef(), -324, 66, 300, 118, TopRight);
	for (int32 I = 0; I < 4; ++I)
	{
		Plan[I] = Words(*In, FString(), FMargin(10, 5 + 27 * I, 280, 27), 14, I ? Paper : Amber);
	}
	// Between the score and the pause button, also in 4:3.
	DrillPanel = Panel(Ink, In);
	See(DrillPanel, false);
	Put(*Strip, DrillPanel.ToSharedRef(), -167, 20, 500, 40, FVector2D(0.5, 0.));
	DrillLine = Words(*In, FString(), FMargin(4, 0, 492, 40), 13, Lime);
	TouchPanel = Panel(Ink, In);
	See(TouchPanel, false);
	Put(*Strip, TouchPanel.ToSharedRef(), -496, -126, 472, 56, BottomRight);
	for (int32 I = 0; I < 3; ++I)
	{
		Touch[I] = Words(*In, FString(), FMargin(4 + 155 * I, 3, 154, 25), 15);
		Speed[I] = Words(*In, FString(), FMargin(4 + 155 * I, 28, 154, 24), 14);
	}
	LeadPanel = Panel(Ink, In);
	See(LeadPanel, false);
	Put(*Strip, LeadPanel.ToSharedRef(), -324, 190, 300, 34, TopRight);
	Lead = Words(*In, FString(), FMargin(10, 3, 280, 27), 14);
}

void SLiveHud::Practice(ELiveWing InWing)
{
	Wing = InWing;
	Drill.Reset();
	LastTick = INDEX_NONE;
	See(DrillPanel, Wing != ELiveWing::None);
	See(TouchPanel, false);
}

bool SLiveHud::TogglePlan()
{
	bPlan = !bPlan;
	return bPlan;
}

void SLiveHud::Announce(const FSimState& State)
{
	for (const FSimEvent& Event : State.Events)
	{
		const FString Text = FootBallNotes::News(Event);
		const bool bNewGoal = Event.Kind == TEXT("goal");
		// A goal stays until its time is over.
		if (Text.IsEmpty() || (bGoal && !bNewGoal))
		{
			continue;
		}
		Say(Headline, Text);
		bGoal = bNewGoal;
		NoticeTime = bNewGoal ? 2.8 : 1.4;
		Notice->SetRenderOpacity(1.f);
		See(Notice, true);
	}
}

void SLiveHud::Advance(double Delta)
{
	if (NoticeTime <= 0. || Current != EScreen::None)
	{
		return;
	}
	NoticeTime = FMath::Max(0., NoticeTime - Delta);
	Notice->SetRenderOpacity(FMath::Min(1., NoticeTime / 0.25));
	if (NoticeTime == 0.)
	{
		See(Notice, false);
		bGoal = false;
	}
}

void SLiveHud::Show(const FSimState& State, const FootBallNotes::FGuide& Guide, double Charge, bool bPad)
{
	Time = FootBallNotes::Clock(State);
	Outcome = FootBallNotes::Result(State);
	const FString Goals = FString::Printf(TEXT("%d – %d"), State.Score[0], State.Score[1]);
	Scoreline = TEXT("藍隊　") + Goals + TEXT("　紅隊");
	Say(Clock, Time);
	Say(Score, Goals);
	Progress->SetWidthOverride(266.f * Unit * FMath::Clamp(State.Tick / (120. * FMath::Max(1, State.Seconds)), 0., 1.));
	Say(Attack, State.AttackZ < 0. ? TEXT("進攻 ↑") : TEXT("進攻 ↓"));
	Say(Selected, State.Selected >= 0 ? FString::Printf(TEXT("藍隊 %d 號"), State.Selected + 1) : FString(TEXT("藍隊")));
	Say(Possession, FootBallNotes::Possession(State));
	const double Energy = State.Energy.IsValidIndex(State.Selected) ? FMath::Clamp(State.Energy[State.Selected], 0., 1.) : 0.;
	Stamina->SetWidthOverride(198.f * Unit * Energy);
	StaminaColor = Energy < 0.25 ? Amber : Lime;
	See(ChargePanel, Charge > 0.);
	ChargeFill->SetWidthOverride(154.f * Unit * FMath::Clamp(Charge, 0., 1.));
	Say(Hint, FootBallNotes::Hint(Guide.Tip, bPad));
	Pin->Set(Guide);

	if (State.Tick != LastTick)
	{
		if (State.Tick < LastTick || State.Tick == 0)
		{
			LastHeader.Reset();
			NoticeTime = 0.;
			bGoal = false;
			See(Notice, false);
		}
		for (const FSimContact& Contact : State.Contacts)
		{
			if (Contact.Action == TEXT("header"))
			{
				LastHeader = FootBallNotes::Who(Contact.Player, State.TeamSize);
			}
		}
		Announce(State);
		LastTick = State.Tick;
		if (Wing != ELiveWing::None)
		{
			Drill.Read(State);
			Say(DrillLine, Drill.Line(Wing == ELiveWing::Left, State.Tick));
			const TArray<FootBallNotes::FDrill::FTouch>& Touches = Drill.Touches();
			See(TouchPanel, !Touches.IsEmpty());
			for (int32 I = 0; I < 3; ++I)
			{
				const bool bShown = Touches.IsValidIndex(I);
				Say(Touch[I], bShown ? Touches[I].Who : FString());
				Say(Speed[I], bShown ? Touches[I].Speed : FString());
				Touch[I]->SetColorAndOpacity(bShown && !Touches[I].bBlue ? Hex(TEXT("ffab91")) : SoftBlue);
			}
		}
	}
	// Trouble with a model is shown unasked.
	const TArray<FString> Lines = FootBallNotes::Pair(State, LastHeader);
	See(PlanPanel, !Lines.IsEmpty() && (bPlan || !State.Pair.bOn));
	for (int32 I = 0; I < 4; ++I)
	{
		Say(Plan[I], Lines.IsValidIndex(I) ? Lines[I] : FString());
	}
	Say(Lead, FootBallNotes::Dribble(State));
	See(LeadPanel, State.Dribble.bPresent && (bPlan || !State.Dribble.bOn));
}

void SLiveHud::Open(EScreen Screen, const FString& Reason)
{
	Current = Screen;
	Buttons.Reset();
	Chosen = 0;
	const bool bOpen = Screen != EScreen::None;
	Strip->SetVisibility(bOpen ? EVisibility::Collapsed : EVisibility::SelfHitTestInvisible);
	Pin->SetVisibility(bOpen ? EVisibility::Collapsed : EVisibility::HitTestInvisible);
	Modal->SetVisibility(bOpen ? EVisibility::SelfHitTestInvisible : EVisibility::Collapsed);
	if (!bOpen)
	{
		Modal->SetContent(SNullWidget::NullWidget);
		return;
	}
	if (Screen == EScreen::Paused)
	{
		Buttons.Add({Wing == ELiveWing::None ? TEXT("繼續比賽") : TEXT("繼續練習"), Resume});
	}
	if (Screen != EScreen::Loading)
	{
		Buttons.Add({Screen != EScreen::Finished ? TEXT("重新開始") : Wing == ELiveWing::None ? TEXT("再踢一場") : TEXT("再練一次"), Restart});
		Buttons.Add({TEXT("回首頁"), Leave});
	}
	Modal->SetContent(Card(Reason));
}

void SLiveHud::Move(int32 By)
{
	if (HasButtons())
	{
		Chosen = (Chosen + By + Buttons.Num()) % Buttons.Num();
	}
}

void SLiveHud::Press()
{
	if (Buttons.IsValidIndex(Chosen))
	{
		// The action may open another screen and replace the buttons.
		const FSimpleDelegate Act = Buttons[Chosen].Act;
		Act.ExecuteIfBound();
	}
}

TSharedRef<SWidget> SLiveHud::Card(const FString& Reason)
{
	const bool bPaused = Current == EScreen::Paused;
	const bool bFinished = Current == EScreen::Finished;
	const float Height = bPaused ? 520 : Current == EScreen::Loading ? 146 : 246;
	TSharedPtr<SConstraintCanvas> In;
	const TSharedRef<SWidget> Body = Panel(Sheet, In);
	Words(*In, bPaused ? TEXT("暫停　·　") + Time : bFinished ? (Wing == ELiveWing::None ? TEXT("終場　·　") + Outcome : FString(TEXT("練習結束")))
		: Current == EScreen::Loading ? TEXT("正在準備比賽…") : TEXT("無法繼續比賽"), FMargin(24, 20, 628, 34), 20, Lime);
	if (bPaused || bFinished)
	{
		Words(*In, Scoreline, FMargin(24, 54, 628, 44), 28);
	}
	if (bPaused)
	{
		static const TCHAR* const Keys[][3] = {
			{TEXT("移動"), TEXT("WASD／方向鍵"), TEXT("左搖桿／十字鍵")}, {TEXT("加速"), TEXT("Shift"), TEXT("RT／RB")},
			{TEXT("趟球"), TEXT("E"), TEXT("按右搖桿")}, {TEXT("起跳"), TEXT("空白鍵"), TEXT("LT")},
			{TEXT("切換球員"), TEXT("Q"), TEXT("LB")}, {TEXT("暫停"), TEXT("P／Esc"), TEXT("Start")},
			{TEXT("回首頁"), TEXT("Backspace"), TEXT("Back")}, {TEXT("鏡頭／日夜"), TEXT("F2／F4"), TEXT("—")},
			{TEXT("傳球"), TEXT("J"), TEXT("A")}, {TEXT("射門"), TEXT("K"), TEXT("B")},
			{TEXT("頭球瞄準"), TEXT("Z C／V X"), TEXT("右搖桿")}, {TEXT("傳中"), TEXT("L"), TEXT("X")},
			{TEXT("長傳"), TEXT("I"), TEXT("LB + X")}, {TEXT("直塞"), TEXT("U"), TEXT("Y")},
			{TEXT("重新開始"), TEXT("R"), TEXT("—")}, {TEXT("練習換邊"), TEXT("Tab"), TEXT("—")}};
		static const TCHAR* const Heads[] = {TEXT("操作"), TEXT("鍵盤"), TEXT("手把")};
		constexpr int32 Rows = UE_ARRAY_COUNT(Keys) / 2;
		const float Left[] = {0, 82, 198}, Wide[] = {82, 116, 116};
		for (int32 Column = 0; Column < 2; ++Column)
		{
			const float X = 20 + 322 * Column;
			Bar(*In, FMargin(X, 108, 314, 28), FSlateColor(Raised));
			for (int32 J = 0; J < 3; ++J)
			{
				Words(*In, Heads[J], FMargin(X + Left[J], 108, Wide[J], 28), 13, Soft);
				for (int32 Row = 0; Row < Rows; ++Row)
				{
					Words(*In, Keys[Column * Rows + Row][J], FMargin(X + Left[J], 137 + Row * 32, Wide[J], 32), 14, J ? Paper : SoftBlue);
				}
			}
		}
		Words(*In, TEXT("按住球路鍵蓄力，放開出球。射門放開時按住瞄準鍵，可指定頭球落點。"), FMargin(24, 404, 628, 28), 15, Soft);
	}
	else if (bFinished)
	{
		Words(*In, File.IsEmpty() ? TEXT("比賽時間　") + Time : TEXT("回放已存　") + FPaths::GetCleanFilename(File), FMargin(24, 105, 628, 36), 16, Soft);
	}
	else if (Current == EScreen::Loading)
	{
		Words(*In, TEXT("正在連接本機模擬器"), FMargin(24, 68, 628, 38), 16, Soft);
	}
	else
	{
		Words(*In, Reason.Left(160), FMargin(36, 58, 604, 98), 15)->SetWrapTextAt(604 * Unit);
	}
	const float From = 338 - (Buttons.Num() * 170 - 12) / 2.f;
	for (int32 I = 0; I < Buttons.Num(); ++I)
	{
		const auto Ring = [this, I] { return I == Chosen ? FSlateColor(Paper) : FSlateColor(FLinearColor::Transparent); };
		const auto Fill = [this, I] { return I == Chosen ? FSlateColor(Lime) : FSlateColor(Raised); };
		const auto Letters = [this, I] { return I == Chosen ? FSlateColor(Dark) : FSlateColor(Paper); };
		Put(*In, SNew(SButton).ButtonStyle(FCoreStyle::Get(), "NoBorder").IsFocusable(false).ContentPadding(0.f)
			.OnHovered_Lambda([this, I] { Chosen = I; })
			.OnClicked_Lambda([this, I] { Chosen = I; Press(); return FReply::Handled(); })
			[
				SNew(SBorder).BorderImage(Plate()).BorderBackgroundColor_Lambda(Ring).Padding(2.f * Unit)
				[
					SNew(SBorder).BorderImage(Plate()).BorderBackgroundColor_Lambda(Fill).HAlign(HAlign_Center).VAlign(VAlign_Center)
					[
						SNew(STextBlock).Text(FText::FromString(Buttons[I].Text)).Font(Font(15)).ColorAndOpacity_Lambda(Letters)
					]
				]
			], From + I * 170, Height - 68, 158, 42);
	}
	return SNew(SOverlay)
		+ SOverlay::Slot()[SNew(SImage).Image(White()).ColorAndOpacity(Hex(TEXT("06101aa6")))]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center)
		[
			SNew(SBox).WidthOverride(676 * Unit).HeightOverride(Height * Unit)[Body]
		];
}
