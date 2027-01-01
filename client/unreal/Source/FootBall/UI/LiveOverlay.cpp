#include "UI/LiveOverlay.h"

#include "Sim/SimState.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

void SLiveOverlay::Construct(const FArguments&)
{
	SetVisibility(EVisibility::HitTestInvisible);
	const auto Text = [](TSharedPtr<STextBlock>& Block, int32 Size)
	{
		return SAssignNew(Block, STextBlock)
			.Font(FCoreStyle::GetDefaultFontStyle("Bold", Size))
			.ShadowOffset(FVector2D(1.5, 1.5))
			.ShadowColorAndOpacity(FLinearColor(0.f, 0.f, 0.f, 0.7f))
			.Justification(ETextJustify::Center);
	};
	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(28.f, 22.f)
		[
			SNew(SBorder)
			.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
			.BorderBackgroundColor(FLinearColor(0.01f, 0.02f, 0.04f, 0.8f))
			.Padding(FMargin(16.f, 8.f))
			[
				Text(Score, 20)
			]
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center)
		[
			Text(Centre, 30)
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Bottom).Padding(0.f, 0.f, 0.f, 62.f)
		[
			Text(Power, 18)
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Bottom).Padding(0.f, 0.f, 0.f, 22.f)
		[
			SNew(STextBlock)
			.Font(FCoreStyle::GetDefaultFontStyle("Regular", 12))
			.ShadowOffset(FVector2D(1., 1.))
			.Text(FText::FromString(TEXT("WASD 移動　Shift 加速　J 傳球　K 射門　L 傳中　I 長傳　U 直塞　E 趟球　空白鍵 起跳　Q 切人　P 暫停　R 重開　F2 鏡頭")))
		]
	];
}

void SLiveOverlay::Show(const FSimState& State, double Charge)
{
	const int32 Clock = State.Tick / 120;
	Score->SetText(FText::FromString(FString::Printf(TEXT("藍 %d : %d 紅　%d:%02d"),
		State.Score[0], State.Score[1], Clock / 60, Clock % 60)));
	Power->SetText(FText::FromString(Charge > 0. ? FString::Printf(TEXT("力量 %d%%"), FMath::RoundToInt32(Charge * 100.)) : FString()));
}

void SLiveOverlay::Message(const FString& Text)
{
	Centre->SetText(FText::FromString(Text));
}
