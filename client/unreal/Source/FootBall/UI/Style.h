#pragma once

#include "Brushes/SlateRoundedBoxBrush.h"
#include "CoreMinimal.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SConstraintCanvas.h"
#include "Widgets/Text/STextBlock.h"

/** Colours and building blocks of every page. */
namespace FootBallStyle
{
	/** Layout numbers are those of the Godot client, for a picture 720 high. Slate counts 1080. */
	constexpr float Unit = 1.5f;

	inline FLinearColor Hex(const TCHAR* Code)
	{
		return FLinearColor::FromSRGBColor(FColor::FromHex(Code));
	}

	inline const FLinearColor Ink = Hex(TEXT("0d1621ee"));
	inline const FLinearColor Sheet = Hex(TEXT("1c232af2"));
	inline const FLinearColor Raised = Hex(TEXT("2a333c"));
	inline const FLinearColor Paper = Hex(TEXT("f3f6f8"));
	inline const FLinearColor Soft = Hex(TEXT("a9b4bd"));
	inline const FLinearColor SoftBlue = Hex(TEXT("96c7ff"));
	inline const FLinearColor Lime = Hex(TEXT("c6f24e"));
	inline const FLinearColor Amber = Hex(TEXT("ffc15c"));
	inline const FLinearColor Dark = Hex(TEXT("14202c"));
	inline const FLinearColor Blue = Hex(TEXT("2f6fe4"));
	inline const FLinearColor Red = Hex(TEXT("ec4a1c"));

	inline FSlateFontInfo Font(float Size)
	{
		return FCoreStyle::GetDefaultFontStyle("Regular", Size * Unit * 0.75f);
	}

	inline const FSlateBrush* Plate()
	{
		static const FSlateRoundedBoxBrush Brush(FLinearColor::White, 8.f * Unit);
		return &Brush;
	}

	inline const FSlateBrush* White()
	{
		return FCoreStyle::Get().GetBrush("WhiteBrush");
	}

	/** Anchor 0..1 picks the corner or edge the position counts from. */
	inline void Put(SConstraintCanvas& Canvas, const TSharedRef<SWidget>& Item, float X, float Y, float W, float H, FVector2D Anchor = FVector2D::ZeroVector)
	{
		Canvas.AddSlot()
			.Anchors(FAnchors(Anchor.X, Anchor.Y))
			.Alignment(FVector2D::ZeroVector)
			.Offset(FMargin(X, Y, W, H) * Unit)
			[
				Item
			];
	}

	inline TSharedRef<STextBlock> Words(SConstraintCanvas& Canvas, const FString& Text, FMargin Box, float Size, const FLinearColor& Color = Paper)
	{
		TSharedRef<STextBlock> Block = SNew(STextBlock)
			.Text(FText::FromString(Text)).Font(Font(Size)).ColorAndOpacity(Color).Justification(ETextJustify::Center);
		Put(Canvas, SNew(SBox).VAlign(VAlign_Center)[Block], Box.Left, Box.Top, Box.Right, Box.Bottom);
		return Block;
	}

	/** A bar whose width can change. */
	inline TSharedRef<SBox> Bar(SConstraintCanvas& Canvas, FMargin Box, TAttribute<FSlateColor> Color)
	{
		TSharedRef<SBox> Fill = SNew(SBox).WidthOverride(Box.Right * Unit)[SNew(SImage).Image(White()).ColorAndOpacity(Color)];
		Put(Canvas, SNew(SBox).HAlign(HAlign_Left)[Fill], Box.Left, Box.Top, Box.Right, Box.Bottom);
		return Fill;
	}

	inline TSharedRef<SBorder> Panel(const FLinearColor& Color, TSharedPtr<SConstraintCanvas>& Inside)
	{
		return SNew(SBorder).BorderImage(Plate()).BorderBackgroundColor(Color).Padding(0.f)
			[
				SAssignNew(Inside, SConstraintCanvas)
			];
	}

	inline void Say(const TSharedPtr<STextBlock>& Block, const FString& Text)
	{
		Block->SetText(FText::FromString(Text));
	}

	inline void See(const TSharedPtr<SWidget>& Item, bool bShown)
	{
		Item->SetVisibility(bShown ? EVisibility::HitTestInvisible : EVisibility::Collapsed);
	}
}
