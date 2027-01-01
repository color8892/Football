#include "Body/SimpleFigure.h"

#include "Body/LiveBody.h"
#include "Components/SceneComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Pitch/Shapes.h"
#include "Sim/Coords.h"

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

void ASimpleFigure::Show(const FLivePose& P)
{
	Next = 0;
	const FVector& Pelvis = P.At[0];
	const FVector& Chest = P.At[1];
	const FVector& Head = P.At[3];
	const FVector HeadUp = P.Axes[3].Y;
	const FVector Spine = P.Axes[0].Y;
	const FVector Front = P.Axes[0].Z;
	// Sizes are depth, width and height in metres.
	Ball(Head, FVector(0.21, 0.19, 0.24), HeadUp, P.Axes[3].Z);
	Ball(Head + HeadUp * 0.045 - P.Axes[3].Z * 0.015, FVector(0.215, 0.205, 0.18), HeadUp, P.Axes[3].Z);
	Bar(Chest, Head, 0.12, 0.12, Front);
	Bar(Pelvis - Spine * 0.02, Chest + Spine * 0.06, 0.34, 0.21, Front);
	Ball(Chest + Spine * 0.05, FVector(0.22, 0.38, 0.20), Spine, Front);
	Ball(Pelvis - Spine * 0.02, FVector(0.25, 0.35, 0.26), Spine, Front);
	for (int32 J = 0; J < 2; ++J)
	{
		const FVector* Arm = P.At + 4 + 3 * J;
		const FVector* Leg = P.At + 10 + 3 * J;
		Ball(Arm[0], FVector(0.15), Spine, Front);
		Bar(Arm[0], Arm[1], 0.115, 0.115, P.Face);
		Ball(Arm[1], FVector(0.085), Spine, Front);
		Bar(Arm[1], Arm[2], 0.075, 0.075, P.Face);
		Ball(Arm[2], FVector(0.085, 0.08, 0.13), Arm[2] - Arm[1], P.Face);
		const FVector Hem = FMath::Lerp(Leg[0], Leg[1], 0.55);
		Bar(Leg[0], Hem, 0.20, 0.20, P.Face);
		Bar(Hem, Leg[1], 0.145, 0.145, P.Face);
		Ball(Leg[1], FVector(0.13), Leg[0] - Leg[1], P.Face);
		Bar(Leg[1], Leg[2], 0.105, 0.105, P.Face);
		const FAxes& Boot = P.Axes[12 + 3 * J];
		Ball(Leg[2] + Boot.Turn(FVector(0., -0.015, 0.049)), FVector(0.271, 0.119, 0.11), Boot.Y, Boot.Z);
	}
	check(Next == Parts.Num());
}
