#include "Body/SimpleFigure.h"

#include "Components/SceneComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Pitch/Shapes.h"
#include "Sim/Coords.h"
#include "Sim/SimState.h"

namespace
{
	const FVector Up(0., 1., 0.);
	constexpr double Limb = 0.452;
	constexpr double Arm = 0.30;

	/** Two equal links from Start to End, bent towards Pole. */
	FVector Joint(const FVector& Start, const FVector& End, const FVector& Pole, double Length)
	{
		const FVector Axis = (End - Start).GetSafeNormal();
		const FVector Bend = (Pole - Axis * FVector::DotProduct(Axis, Pole)).GetSafeNormal();
		const double Rise = Length * Length - FVector::DistSquared(Start, End) * 0.25;
		return (Start + End) * 0.5 + Bend * FMath::Sqrt(FMath::Max(0.0001, Rise));
	}
}

FFigurePose FFigurePose::From(const FSimPlayer& Player)
{
	FFigurePose Out;
	Out.Face = FVector(Player.Face.X, 0., Player.Face.Z).GetSafeNormal();
	if (Out.Face.IsZero())
	{
		Out.Face = FVector(0., 0., -1.);
	}
	Out.Across = FVector::CrossProduct(Up, Out.Face);
	Out.Head = Player.Points[0];
	Out.Chest = Player.Points[1];
	Out.Pelvis = Player.Points[2];
	const TArray<FVector>& Solved = Player.Joints;
	const bool bSolved = Solved.Num() == 16;
	Out.Neck = bSolved ? Out.Head + Solved[2] - Solved[3]
		: Out.Head - (Out.Head - Out.Chest).GetSafeNormal() * 0.18;
	const FVector Spine = (Out.Chest - Out.Pelvis).GetSafeNormal();
	FVector Side = FVector::CrossProduct(Spine, Out.Face).GetSafeNormal();
	if (Side.IsZero())
	{
		// Flat on the ground, along the facing.
		Side = Out.Across;
	}
	const double ToeHeight = Player.Boot > 0.05 ? 0.015 : -0.025;
	for (int32 J = 0; J < 2; ++J)
	{
		const double Sign = 1. - 2. * J;
		const int32 A = 4 + 3 * J;
		Out.Shoulder[J] = bSolved ? Solved[A] : Out.Chest + Side * Sign * 0.19;
		Out.Wrist[J] = bSolved ? Solved[A + 2] : Player.Points[5 + J];
		Out.Elbow[J] = bSolved ? Solved[A + 1]
			: Joint(Out.Shoulder[J], Out.Wrist[J], Side * Sign * 0.5 - Out.Face, Arm);
		Out.Elbow[J].Y = FMath::Max(Out.Elbow[J].Y, 0.045);

		const int32 L = 10 + 3 * J;
		Out.Hip[J] = bSolved ? Solved[L] : Out.Pelvis + Out.Across * Sign * 0.095;
		Out.Toe[J] = Player.Points[3 + J];
		// A foot left behind stands on its toes.
		const double Behind = FVector::DotProduct(Out.Hip[J] - Out.Toe[J], Out.Face);
		const FQuat Heel(Out.Across, FMath::SmoothStep(0.03, 0.36, Behind) * 0.75);
		Out.Ankle[J] = Out.Toe[J] - Heel.RotateVector(Up * ToeHeight + Out.Face * 0.11);
		FVector Pole = Out.Face + Out.Across * Sign * 0.16;
		if (bSolved)
		{
			const FVector Bent = Solved[L + 1] - (Out.Hip[J] + Solved[L + 2]) * 0.5;
			Pole = FMath::Lerp(Pole, Bent.GetSafeNormal(), FMath::SmoothStep(0.02, 0.10, Bent.Size()));
		}
		Out.Knee[J] = Joint(Out.Hip[J], Out.Ankle[J], Pole, Limb);
		Out.Knee[J].Y = FMath::Max(Out.Knee[J].Y, 0.045);
	}
	return Out;
}

bool FFigurePose::IsFinite() const
{
	static_assert(sizeof(FFigurePose) == 20 * sizeof(FVector));
	const FVector* First = &Head;
	for (int32 I = 0; I < 20; ++I)
	{
		if (First[I].ContainsNaN())
		{
			return false;
		}
	}
	return true;
}

ASimpleFigure::ASimpleFigure()
{
	PrimaryActorTick.bCanEverTick = false;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
}

int32 ASimpleFigure::Add(bool bBall, const FLinearColor& Color)
{
	return Parts.Add(FootBallShapes::Add(*this, bBall ? FootBallShapes::Sphere() : FootBallShapes::Cylinder(), Color));
}

/** The parts are added in the order in which Show places them. */
void ASimpleFigure::Dress(bool bBlue, bool bKeeper, int32 Number)
{
	using FootBallShapes::Hex;
	const FLinearColor Shirt = bKeeper ? Hex(bBlue ? TEXT("e8c21f") : TEXT("37b36b"))
		: Hex(bBlue ? TEXT("2f6fe4") : TEXT("ec4a1c"));
	const FLinearColor Shorts = Hex(bBlue ? TEXT("16233c") : TEXT("f4f1e8"));
	const FLinearColor Socks = bBlue ? Hex(TEXT("f4f1e8")) : Shirt;
	const TCHAR* Skins[] = {TEXT("c48153"), TEXT("e0b08c"), TEXT("8d5a3b"), TEXT("d39b72")};
	const FLinearColor Skin = Hex(Skins[(Number * 5 + int32(bBlue) * 2) % 4]);
	const FLinearColor Hands = bKeeper ? Hex(TEXT("f4f1e8")) : Skin;
	const FLinearColor Boots = Hex(Number % 3 ? TEXT("1b1f29") : TEXT("e9e9e4"));
	Add(true, Skin);
	Add(true, Hex(TEXT("291e24")));
	Add(false, Skin);
	Add(false, Shirt);
	Add(true, Shirt);
	Add(true, Shorts);
	for (int32 J = 0; J < 2; ++J)
	{
		Add(true, Shirt);
		Add(false, Shirt);
		Add(true, Skin);
		Add(false, Skin);
		Add(true, Hands);
		Add(false, Shorts);
		Add(false, Skin);
		Add(true, Skin);
		Add(false, Socks);
		Add(true, Boots);
	}
}

void ASimpleFigure::Bar(const FVector& From, const FVector& To, double Width, double Depth, const FVector& Forward)
{
	using namespace FootBallCoords;
	const FQuat Turn = FRotationMatrix::MakeFromZX(Direction(To - From), Direction(Forward)).ToQuat();
	Parts[Next++]->SetWorldTransform(FTransform(Turn, Position((From + To) * 0.5),
		FVector(Depth, Width, FMath::Max(0.01, FVector::Dist(From, To)))));
}

void ASimpleFigure::Ball(const FVector& At, const FVector& Size, const FVector& Above, const FVector& Forward)
{
	using namespace FootBallCoords;
	const FQuat Turn = FRotationMatrix::MakeFromZX(Direction(Above), Direction(Forward)).ToQuat();
	Parts[Next++]->SetWorldTransform(FTransform(Turn, Position(At), Size));
}

void ASimpleFigure::Show(const FFigurePose& P)
{
	Next = 0;
	const FVector HeadUp = (P.Head - P.Neck).GetSafeNormal();
	const FVector Spine = (P.Chest - P.Pelvis).GetSafeNormal();
	// Sizes are depth, width and height in metres.
	Ball(P.Head, FVector(0.21, 0.19, 0.24), HeadUp, P.Face);
	Ball(P.Head + HeadUp * 0.045 - P.Face * 0.015, FVector(0.215, 0.205, 0.18), HeadUp, P.Face);
	Bar(P.Chest, P.Head, 0.12, 0.12, P.Face);
	Bar(P.Pelvis - Spine * 0.02, P.Chest + Spine * 0.06, 0.34, 0.21, P.Face);
	Ball(P.Chest + Spine * 0.05, FVector(0.22, 0.38, 0.20), Spine, P.Face);
	Ball(P.Pelvis - Spine * 0.02, FVector(0.25, 0.35, 0.26), Spine, P.Face);
	for (int32 J = 0; J < 2; ++J)
	{
		Ball(P.Shoulder[J], FVector(0.15), Spine, P.Face);
		Bar(P.Shoulder[J], P.Elbow[J], 0.115, 0.115, P.Face);
		Ball(P.Elbow[J], FVector(0.085), Spine, P.Face);
		Bar(P.Elbow[J], P.Wrist[J], 0.075, 0.075, P.Face);
		Ball(P.Wrist[J], FVector(0.085, 0.08, 0.13), P.Wrist[J] - P.Elbow[J], P.Face);
		const FVector Hem = FMath::Lerp(P.Hip[J], P.Knee[J], 0.55);
		Bar(P.Hip[J], Hem, 0.20, 0.20, P.Face);
		Bar(Hem, P.Knee[J], 0.145, 0.145, P.Face);
		Ball(P.Knee[J], FVector(0.13), P.Hip[J] - P.Knee[J], P.Face);
		Bar(P.Knee[J], P.Ankle[J], 0.105, 0.105, P.Face);
		// The boot ends a little beyond the toe marker, which is its middle.
		const FVector Sole = (P.Toe[J] - P.Ankle[J]).GetSafeNormal();
		Ball(P.Ankle[J] + Sole * 0.05, FVector(0.28, 0.105, 0.10),
			FVector::CrossProduct(Sole, P.Across).GetSafeNormal(), Sole);
	}
	check(Next == Parts.Num());
}
