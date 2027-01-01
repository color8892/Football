#include "Pitch/StadiumActor.h"

#include "Components/InstancedStaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Pitch/Shapes.h"
#include "ProceduralMeshComponent.h"
#include "Sim/Coords.h"
#include "StaticMeshAttributes.h"

using FootBallShapes::Hex;

namespace
{
	constexpr double RowDepth = 0.82;
	constexpr double SeatWidth = 0.62;
	constexpr double BoardHeight = 0.95;
	/** First row and the one behind the last. */
	constexpr int32 Tiers[2][2] = {{0, 18}, {21, 36}};
	constexpr int32 Top = 36;

	/** Height of a row above the grass. The upper tier starts behind a ledge. */
	double Rise(int32 Row) { return 1.3 + Row * 0.44 + FMath::Max(0., Row - 19.) * 0.12 + (Row >= 20 ? 2.2 : 0.); }

	/** What a part of a spectator wears, as Crowd in tools/make_look.py reads it. */
	enum EWear { Shirt, Skin, Hair, Legs };

	struct FFigure
	{
		FMeshDescription Mesh;
		FStaticMeshAttributes Attributes;
		FPolygonGroupID Group;

		FFigure() : Attributes(Mesh)
		{
			Attributes.Register();
			Group = Mesh.CreatePolygonGroup();
			Attributes.GetPolygonGroupMaterialSlotNames()[Group] = TEXT("Crowd");
		}

		FVertexInstanceID Corner(const FVector3f& At, const FVector3f& Normal, EWear Wear)
		{
			const FVertexID Vertex = Mesh.CreateVertex();
			Attributes.GetVertexPositions()[Vertex] = At;
			const FVertexInstanceID Made = Mesh.CreateVertexInstance(Vertex);
			Attributes.GetVertexInstanceNormals()[Made] = Normal.GetSafeNormal();
			Attributes.GetVertexInstanceTangents()[Made] = FVector3f(0.f, 0.f, 1.f);
			Attributes.GetVertexInstanceBinormalSigns()[Made] = 1.f;
			Attributes.GetVertexInstanceColors()[Made] = FVector4f(1.f, 1.f, 1.f, 1.f);
			Attributes.GetVertexInstanceUVs().Set(Made, 0, FVector2f(0.25f * int32(Wear), At.Z));
			return Made;
		}

		void Face(FVertexInstanceID A, FVertexInstanceID B, FVertexInstanceID C)
		{
			Mesh.CreateTriangle(Group, {A, B, C});
		}

		/** Rings of depth, width and height above one another, centred X ahead. */
		void Turned(std::initializer_list<FVector3f> Rings, float Ahead, int32 Sides, EWear Wear)
		{
			TArray<FVertexInstanceID> Past;
			const FVector3f* Ring = Rings.begin();
			for (int32 R = 0; R < int32(Rings.size()); ++R)
			{
				TArray<FVertexInstanceID> Now;
				const FVector3f& Near = Ring[FMath::Max(0, R - 1)];
				const FVector3f& Next = Ring[FMath::Min(int32(Rings.size()) - 1, R + 1)];
				const float Lean = (Near.X - Next.X) / FMath::Max(1.f, Next.Z - Near.Z);
				for (int32 S = 0; S < Sides; ++S)
				{
					float Sin, Cos;
					FMath::SinCos(&Sin, &Cos, 2.f * UE_PI * (S + 0.5f) / Sides);
					Now.Add(Corner(FVector3f(Ahead + Cos * Ring[R].X, Sin * Ring[R].Y, Ring[R].Z), FVector3f(Cos, Sin, Lean), Wear));
				}
				for (int32 S = 0; R && S < Sides; ++S)
				{
					const int32 T = (S + 1) % Sides;
					Face(Past[S], Now[T], Past[T]);
					Face(Past[S], Now[S], Now[T]);
				}
				Past = MoveTemp(Now);
			}
		}
	};

	/** Somebody on a seat, looking along +X. */
	UStaticMesh* Spectator(UObject* Outer)
	{
		FFigure Figure;
		Figure.Turned({{12, 19, 12}, {11, 22, 55}, {9, 18, 70}, {4, 6, 76}}, 0.f, 6, Shirt);
		Figure.Turned({{5, 5, 74}, {9, 8, 82}, {10, 8.5f, 92}}, 2.f, 6, Skin);
		Figure.Turned({{10.5f, 9.5f, 89}, {9, 8, 98}, {1, 1, 101}}, 0.f, 6, Hair);
		Figure.Turned({{19, 17, 10}, {19, 17, 24}, {17, 15, 26}}, 20.f, 4, Legs);
		UStaticMesh* Mesh = NewObject<UStaticMesh>(Outer);
		FStaticMaterial& Slot = Mesh->GetStaticMaterials().Add_GetRef(FStaticMaterial(nullptr, TEXT("Crowd")));
#if WITH_EDITORONLY_DATA
		Slot.ImportedMaterialSlotName = TEXT("Crowd");
#endif
		// Only the editor works this out. The texture streamer asks for it.
		Slot.UVChannelData = FMeshUVChannelInfo(1.f);
		UStaticMesh::FBuildMeshDescriptionsParams Params;
		Params.bFastBuild = true;
		Params.bMarkPackageDirty = false;
		Params.bCommitMeshDescription = false;
		Mesh->BuildFromMeshDescriptions({&Figure.Mesh}, Params);
		return Mesh;
	}

	struct FStrips
	{
		TArray<FVector> Points, Normals;
		TArray<int32> Triangles;
		TArray<FVector2D> UVs;
		TArray<FLinearColor> Colors;

		/** Corners in order around the strip, in simulator axes. */
		void Add(const FVector (&P)[4], const FVector& Normal, const FLinearColor& Color, double U0 = 0., double U1 = 1.)
		{
			const int32 First = Points.Num();
			const FVector2D Corner[] = {{U0, 1.}, {U1, 1.}, {U1, 0.}, {U0, 0.}};
			for (int32 I = 0; I < 4; ++I)
			{
				Points.Add(FootBallCoords::Position(P[I]));
				Normals.Add(FootBallCoords::Direction(Normal));
				Colors.Add(Color);
				UVs.Add(Corner[I]);
			}
			// The side that the normal points to is the front.
			const FVector Way = FVector::CrossProduct(Points[First + 1] - Points[First], Points[First + 2] - Points[First]);
			if (FVector::DotProduct(Way, Normals[First]) > 0.)
			{
				Triangles.Append({First, First + 2, First + 1, First, First + 3, First + 2});
			}
			else
			{
				Triangles.Append({First, First + 1, First + 2, First, First + 2, First + 3});
			}
		}

		UProceduralMeshComponent* Make(AActor& Owner, UMaterialInterface* Material, bool bShadow)
		{
			UProceduralMeshComponent* Part = NewObject<UProceduralMeshComponent>(&Owner);
			Part->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			Part->SetCastShadow(bShadow);
			Part->bCastShadowAsTwoSided = true;
			Part->SetupAttachment(Owner.GetRootComponent());
			Part->RegisterComponent();
			Owner.AddInstanceComponent(Part);
			Part->CreateMeshSection_LinearColor(0, Points, Triangles, Normals, UVs, Colors, {}, false);
			Part->SetMaterial(0, Material);
			return Part;
		}
	};
}

AStadiumActor::AStadiumActor()
{
	PrimaryActorTick.bCanEverTick = false;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
}

void AStadiumActor::Edge(int32 Side, double Far, FVector& From, FVector& To, FVector& Out) const
{
	const double X = Wide + 10.5 + Far;
	const double Z = Deep + 8.5 + Far;
	if (Side == 1)
	{
		From = FVector(-X, 0., -Z);
		To = FVector(X, 0., -Z);
		Out = FVector(0., 0., -1.);
	}
	else
	{
		const double S = Side - 1.;
		From = FVector(S * X, 0., Z);
		To = FVector(S * X, 0., -Z);
		Out = FVector(S, 0., 0.);
	}
}

void AStadiumActor::Build(double HalfWidth, double HalfLength)
{
	Wide = HalfWidth;
	Deep = HalfLength;
	Person = Spectator(this);
	if (UMaterialInterface* Base = FootBallShapes::Look(TEXT("Crowd")))
	{
		Fans = UMaterialInstanceDynamic::Create(Base, this);
	}
	if (UMaterialInterface* Base = FootBallShapes::Look(TEXT("Concrete")))
	{
		Walls = UMaterialInstanceDynamic::Create(Base, this);
	}
	FRandomStream Dice(11);
	for (int32 Side = 0; Side < 3; ++Side)
	{
		Stand(Side, Dice);
	}
	Boards();
}

void AStadiumActor::Stand(int32 Side, FRandomStream& Dice)
{
	FStrips Body, Cover;
	FVector Out, Ignored;
	Edge(Side, 0., Ignored, Ignored, Out);
	const FVector Up(0., 1., 0.);
	const auto Strip = [&](FStrips& To, double FarA, double HighA, double FarB, double HighB, const FVector& Normal, const TCHAR* Color)
	{
		FVector P[4];
		Edge(Side, FarA, P[0], P[1], Ignored);
		Edge(Side, FarB, P[3], P[2], Ignored);
		P[0].Y = P[1].Y = HighA;
		P[2].Y = P[3].Y = HighB;
		To.Add(P, Normal, Hex(Color));
	};
	const auto Far = [](double Row) { return Row * RowDepth; };
	Strip(Body, -0.4, 0., -0.4, Rise(0) + 0.2, -Out, TEXT("46586c"));
	Strip(Body, -0.4, Rise(0) + 0.2, 0., Rise(0), Up, TEXT("dfe5ea"));
	for (const auto& Tier : Tiers)
	{
		for (int32 Row = Tier[0]; Row < Tier[1]; ++Row)
		{
			Strip(Body, Far(Row), Rise(Row), Far(Row + 1), Rise(Row), Up, TEXT("77818b"));
			Strip(Body, Far(Row + 1), Rise(Row), Far(Row + 1), Rise(Row + 1), -Out, TEXT("545f6b"));
		}
	}
	// Between the tiers: a dark passage with a bright rail above it.
	Strip(Body, Far(18), Rise(18), Far(21), Rise(18), Up, TEXT("303841"));
	Strip(Body, Far(21), Rise(18), Far(21), Rise(21) - 1., -Out, TEXT("20262d"));
	Strip(Body, Far(21) - 0.1, Rise(21) - 1., Far(21) - 0.1, Rise(21) + 0.3, -Out, TEXT("dfe5ea"));
	// Back wall and roof.
	const double High = Rise(Top);
	Strip(Body, Far(Top), High, Far(Top), High + 6.5, -Out, TEXT("39434e"));
	Strip(Cover, Far(Top), High + 6.5, Far(14), High + 8.5, -Up, TEXT("8a939c"));
	Strip(Cover, Far(14), High + 8.5, Far(14), High + 9.3, -Out, TEXT("e9eef2"));
	Body.Make(*this, Walls, false);
	// Only the roof is high enough to shade the grass.
	Cover.Make(*this, Walls, true);

	if (!Fans)
	{
		return;
	}
	UInstancedStaticMeshComponent* Crowd = NewObject<UInstancedStaticMeshComponent>(this);
	Crowd->SetStaticMesh(Person);
	Crowd->SetMaterial(0, Fans);
	Crowd->SetNumCustomDataFloats(6);
	Crowd->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Crowd->SetCastShadow(false);
	Crowd->SetAffectDistanceFieldLighting(false);
	Crowd->SetAffectDynamicIndirectLighting(false);
	Crowd->SetupAttachment(RootComponent);
	Crowd->RegisterComponent();
	AddInstanceComponent(Crowd);
	Crowds.Add(Crowd);

	const TCHAR* const Plain[] = {TEXT("d9dce0"), TEXT("20252d"), TEXT("5b6470"), TEXT("8a7a66"), TEXT("27405f"), TEXT("6b2f34"), TEXT("b9a789"), TEXT("3f5a45")};
	TArray<FTransform> Spots;
	TArray<float> Data;
	const FQuat Turn = FRotationMatrix::MakeFromXZ(FootBallCoords::Direction(-Out), FVector::UpVector).ToQuat();
	for (const auto& Tier : Tiers)
	{
		for (int32 Row = Tier[0]; Row < Tier[1]; ++Row)
		{
			FVector From, To;
			Edge(Side, Far(Row + 0.5), From, To, Ignored);
			const double Length = FVector::Dist(From, To);
			const FVector Along = (To - From) / Length;
			for (int32 K = 0; K < int32(Length / SeatWidth); ++K)
			{
				const double S = (K + 0.5) * SeatWidth;
				// Stairs every twelve metres, and a few empty seats.
				if (FMath::Fmod(S - Length * 0.5 + 0.6 + 1200., 12.) < 1.2 || Dice.FRand() < 0.05f)
				{
					continue;
				}
				const FVector At = From + Along * (S + Dice.FRandRange(-0.07f, 0.07f)) + Up * Rise(Row);
				Spots.Emplace(Turn * FQuat(FVector::UpVector, Dice.FRandRange(-0.25f, 0.25f)), FootBallCoords::Position(At), FVector(Dice.FRandRange(0.92f, 1.08f)));
				// Blue on one half, red on the other, mixed around the middle.
				const bool bRed = Dice.FRand() > FMath::SmoothStep(-14., 14., At.Z);
				const bool bOwn = Dice.FRand() < 0.62f;
				FLinearColor Cloth = Hex(Plain[Dice.RandHelper(UE_ARRAY_COUNT(Plain))]);
				if (bOwn)
				{
					Cloth = Hex(Dice.FRand() < 0.18f ? TEXT("eef0f2") : bRed ? TEXT("d9481f") : TEXT("2b66d0"));
				}
				Cloth *= Dice.FRandRange(0.55f, 1.f);
				Data.Append({Cloth.R, Cloth.G, Cloth.B, Dice.FRand(), bOwn ? (bRed ? 1.f : 0.f) : 0.5f, Dice.FRand() * Dice.FRand()});
			}
		}
	}
	Crowd->AddInstances(Spots, false, true, false);
	for (int32 I = 0; I < Spots.Num(); ++I)
	{
		Crowd->SetCustomData(I, MakeArrayView(Data).Slice(I * 6, 6), false);
	}
	Crowd->MarkRenderStateDirty();
}

void AStadiumActor::Boards()
{
	UMaterialInterface* Base = FootBallShapes::Look(TEXT("Board"));
	if (!Base)
	{
		return;
	}
	struct FAdvert { const TCHAR* Text; const TCHAR* Back; const TCHAR* Ink; };
	static const FAdvert Adverts[] = {
		{TEXT("FOOTBALL LAB"), TEXT("0b3b8f"), TEXT("ffffff")}, {TEXT("ONE TOUCH"), TEXT("f2f4f5"), TEXT("c8102e")},
		{TEXT("PLAY THE NEXT PASS"), TEXT("0f1720"), TEXT("bbff65")}, {TEXT("120 STEPS A SECOND"), TEXT("c8102e"), TEXT("ffffff")},
		{TEXT("KEEP THE BALL"), TEXT("0f7a4a"), TEXT("ffffff")}, {TEXT("ELEVEN AGAINST ELEVEN"), TEXT("f7c600"), TEXT("101820")}};
	TArray<FootBallShapes::FLabel> Labels;
	for (const FAdvert& Advert : Adverts)
	{
		Labels.Add({Advert.Text, Hex(Advert.Back), Hex(Advert.Ink)});
	}
	Words = FootBallShapes::Print(*this, Labels, FIntPoint(4096, 64), 30);
	Leds = UMaterialInstanceDynamic::Create(Base, this);
	Leds->SetTextureParameterValue(TEXT("Words"), Words);

	const double X = Wide + 7.2;
	const double Z = Deep + 5.6;
	const FVector Corners[] = {{X, 0., Z}, {X, 0., -Z}, {-X, 0., -Z}, {-X, 0., Z}};
	const FVector Inward[] = {{-1., 0., 0.}, {0., 0., 1.}, {1., 0., 0.}, {0., 0., -1.}};
	FStrips Strip;
	double Far = 0.;
	for (int32 I = 0; I < 4; ++I)
	{
		// Read from the pitch, the words run from left to right.
		const FVector A = Corners[(I + 1) % 4];
		const FVector B = Corners[I];
		const double Next = Far + FVector::Dist(A, B);
		const FVector Rise(0., BoardHeight, 0.);
		Strip.Add({A, B, B + Rise, A + Rise}, Inward[I], FLinearColor::White, Far / 61., Next / 61.);
		Far = Next;
	}
	Strip.Make(*this, Leds, false);
}

void AStadiumActor::Show(double Clock, int32 Blue, int32 Red)
{
	const int32 Now[] = {Blue, Red};
	FLinearColor Joy(0.f, 0.f, 0.f);
	for (int32 Team = 0; Team < 2; ++Team)
	{
		if (Now[Team] > Goals[Team])
		{
			Since[Team] = Clock;
		}
		Goals[Team] = Now[Team];
		const double Age = Clock - Since[Team];
		Joy.Component(Team) = Age < 0. ? 0.f : float(FMath::SmoothStep(0., 0.5, Age) * (1. - FMath::SmoothStep(7., 11., Age)));
	}
	if (Fans)
	{
		Fans->SetScalarParameterValue(TEXT("Clock"), Clock);
		Fans->SetVectorParameterValue(TEXT("Joy"), Joy);
	}
	if (Leds)
	{
		Leds->SetScalarParameterValue(TEXT("Clock"), Clock);
	}
}

void AStadiumActor::Light(bool bNight)
{
	// The floodlights aim at the grass. What they leave on the stands is less.
	for (UMaterialInstanceDynamic* Dark : {Fans.Get(), Walls.Get()})
	{
		if (Dark)
		{
			Dark->SetScalarParameterValue(TEXT("Dim"), bNight ? 0.4f : 1.f);
		}
	}
	if (Leds)
	{
		// The boards shine by themselves, and the picture is exposed the same by day and night.
		Leds->SetScalarParameterValue(TEXT("Glow"), bNight ? 0.75f : 1.1f);
	}
}

int32 AStadiumActor::Spectators() const
{
	int32 Count = 0;
	for (const UInstancedStaticMeshComponent* Crowd : Crowds)
	{
		Count += Crowd->GetInstanceCount();
	}
	return Count;
}
