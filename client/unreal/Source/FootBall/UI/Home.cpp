#include "UI/Home.h"

#include "UI/Style.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/SOverlay.h"

using namespace FootBallStyle;

void SHome::Play(ELiveWing Wing)
{
	Setup->Wing = Wing;
	OnPlay.ExecuteIfBound();
}

void SHome::Construct(const FArguments& Args)
{
	Setup = Args._Setup;
	OnPlay = Args._OnPlay;
	OnLeave = Args._OnLeave;
	SetVisibility(EVisibility::SelfHitTestInvisible);
	// Narrow enough for 4:3.
	constexpr float Wide = 900.f, Gap = 16.f;
	TSharedPtr<SConstraintCanvas> In;
	const TSharedRef<SWidget> Body = SNew(SBox).WidthOverride(Wide * Unit).HeightOverride(560.f * Unit)[SAssignNew(In, SConstraintCanvas)];

	Words(*In, TEXT("FootBall"), FMargin(0, 0, Wide, 62), 44, Paper);
	Words(*In, TEXT("11 對 11　控制藍隊上場"), FMargin(0, 62, Wide, 30), 16, Soft);
	Words(*In, TEXT("球員 AI"), FMargin(0, 292, Wide, 28), 15, Soft);

	const auto Add = [&](int32 Row, FMargin Box, float Size, TFunction<FString()> Text, const TCHAR* Small, const TCHAR* About,
		TFunction<void()> Act, TFunction<bool()> Lit, bool bReady)
	{
		const int32 I = Items.Add({Row, Box.Left + Box.Right / 2, MoveTemp(Text), About, MoveTemp(Act), MoveTemp(Lit), bReady});
		const auto Ring = [this, I] { return FSlateColor(I == Chosen ? Paper : FLinearColor::Transparent); };
		const auto Fill = [this, I] { return FSlateColor(Items[I].Lit() ? Lime : Sheet); };
		const auto Letters = [this, I] { return FSlateColor(Items[I].Lit() ? Dark : Items[I].bReady ? Paper : Soft); };
		const TSharedRef<SWidget> Head = SNew(STextBlock).Font(Font(Size)).Justification(ETextJustify::Center)
			.Text_Lambda([this, I] { return FText::FromString(Items[I].Text()); }).ColorAndOpacity_Lambda(Letters);
		const TSharedRef<SOverlay> Face = SNew(SOverlay)
			+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center).Padding(0.f, 0.f, 0.f, *Small ? 26.f * Unit : 0.f)[Head];
		if (*Small)
		{
			Face->AddSlot().HAlign(HAlign_Center).VAlign(VAlign_Center).Padding(0.f, 40.f * Unit, 0.f, 0.f)
			[
				SNew(STextBlock).Font(Font(14)).Text(FText::FromString(Small)).ColorAndOpacity_Lambda([this, I]
				{
					return FSlateColor(Items[I].Lit() ? Dark : Soft);
				})
			];
		}
		Put(*In, SNew(SButton).ButtonStyle(FCoreStyle::Get(), "NoBorder").IsFocusable(false).ContentPadding(0.f)
			.OnHovered_Lambda([this, I] { Chosen = I; })
			.OnClicked_Lambda([this, I] { Chosen = I; Press(); return FReply::Handled(); })
			[
				SNew(SBorder).BorderImage(Plate()).BorderBackgroundColor_Lambda(Ring).Padding(2.f * Unit)
				[
					SNew(SBorder).BorderImage(Plate()).BorderBackgroundColor_Lambda(Fill).Padding(0.f)[Face]
				]
			], Box.Left, Box.Top, Box.Right, Box.Bottom);
	};
	const auto Plain = [](const TCHAR* Text) { return [Text] { return FString(Text); }; };
	const auto Switch = [](const TCHAR* Name, TFunction<bool()> On) { return [Name, On] { return FString(Name) + (On() ? TEXT("：開") : TEXT("：關")); }; };
	const auto Never = [] { return false; };

	constexpr float Third = (Wide - 2 * Gap) / 3;
	Add(0, FMargin(0, 120, Third, 130), 28, Plain(TEXT("即時對戰")), TEXT("2 分鐘"), TEXT("踢一場完整比賽。比賽結束後會存下回放。"),
		[this] { Play(ELiveWing::None); }, [] { return true; }, true);
	Add(0, FMargin(Third + Gap, 120, Third, 130), 28, Plain(TEXT("左路傳中")), TEXT("練習 20 秒"), TEXT("從左邊路帶球，練習傳中與爭頂。你動了才開始計時。"),
		[this] { Play(ELiveWing::Left); }, Never, true);
	Add(0, FMargin(2 * (Third + Gap), 120, Third, 130), 28, Plain(TEXT("右路傳中")), TEXT("練習 20 秒"), TEXT("從右邊路帶球，練習傳中與爭頂。你動了才開始計時。"),
		[this] { Play(ELiveWing::Right); }, Never, true);

	constexpr float Quarter = (Wide - 3 * Gap) / 4;
	const auto At = [](int32 K) { return FMargin(K * (Quarter + Gap), 328, Quarter, 46); };
	const TFunction<bool()> Aerial = [this] { return Setup->Aerial > 0; }, Square = [this] { return Setup->bSquareUp; },
		Pair = [this] { return Setup->bPair; }, Dribble = [this] { return Setup->bDribble; };
	const bool bPair = Setup->HasPair(), bDribble = Setup->HasDribble();
	Add(1, At(0), 17, Switch(TEXT("進階爭頂"), Aerial), TEXT(""), TEXT("球員更會搶點。J 回做會頂給指定隊友。"),
		[this] { Setup->ToggleAerial(); }, Aerial, true);
	Add(1, At(1), 17, Switch(TEXT("後衛搶球"), Square), TEXT(""), TEXT("後衛更早看出誰要頂球，並面向來球起跳。會一併開啟進階爭頂。"),
		[this] { Setup->ToggleSquareUp(); }, Square, true);
	Add(1, At(2), 17, Switch(TEXT("AI 傳中"), Pair), TEXT(""), bPair ? TEXT("實驗功能。照訓練過的模型傳中與搶點。比賽中按 F3 看決策。")
		: TEXT("找不到模型檔，不能開啟。"), [this] { Setup->bPair = !Setup->bPair; }, Pair, bPair || Setup->bPair);
	Add(1, At(3), 17, Switch(TEXT("AI 盤帶"), Dribble), TEXT(""), bDribble ? TEXT("實驗功能。對手照訓練過的模型選帶球方向。比賽中按 F3 看決策。")
		: TEXT("找不到模型檔，不能開啟。"), [this] { Setup->bDribble = !Setup->bDribble; }, Dribble, bDribble || Setup->bDribble);
	Add(2, FMargin((Wide - 158) / 2, 440, 158, 42), 15, Plain(TEXT("離開遊戲")), TEXT(""), TEXT("關閉 FootBall。"),
		[this] { OnLeave.ExecuteIfBound(); }, Never, true);

	TSharedPtr<SConstraintCanvas> Line;
	Put(*In, Panel(Ink, Line), 0, 390, Wide, 34);
	Put(*Line, SNew(SBox).VAlign(VAlign_Center)
		[
			SNew(STextBlock).Font(Font(15)).ColorAndOpacity(Paper).Justification(ETextJustify::Center)
				.Text_Lambda([this] { return FText::FromString(Items[Chosen].About); })
		], 0, 0, Wide, 34);
	Words(*In, TEXT("方向鍵／左搖桿 選擇　　Enter／A 確定　　也可用滑鼠"), FMargin(0, 500, Wide, 30), 14, Soft);

	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()[SNew(SImage).Image(White()).ColorAndOpacity(Hex(TEXT("06101ac0")))]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center)[Body]
	];
}

void SHome::Move(int32 Right, int32 Down)
{
	const FItem& From = Items[Chosen];
	if (Right)
	{
		const int32 Next = Chosen + Right;
		if (Items.IsValidIndex(Next) && Items[Next].Row == From.Row)
		{
			Chosen = Next;
		}
		return;
	}
	int32 Best = INDEX_NONE;
	for (int32 I = 0; I < Items.Num(); ++I)
	{
		if (Items[I].Row == From.Row + Down
			&& (Best == INDEX_NONE || FMath::Abs(Items[I].Middle - From.Middle) < FMath::Abs(Items[Best].Middle - From.Middle)))
		{
			Best = I;
		}
	}
	Chosen = Best == INDEX_NONE ? Chosen : Best;
}

void SHome::Press()
{
	if (Items[Chosen].bReady)
	{
		// The page may be gone afterwards.
		const TFunction<void()> Act = Items[Chosen].Act;
		Act();
	}
}
