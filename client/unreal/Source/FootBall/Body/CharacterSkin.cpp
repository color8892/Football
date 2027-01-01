#include "Body/CharacterSkin.h"

#include "Animation/AnimInstanceProxy.h"
#include "AnimationRuntime.h"
#include "Body/LiveBody.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/SkeletalMesh.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/CommandLine.h"
#include "Misc/PackageName.h"
#include "Misc/Parse.h"
#include "Pitch/Shapes.h"
#include "Sim/Coords.h"
#include "UObject/Package.h"

namespace
{
	enum : int32
	{
		Hips, Spine, Spine1, Spine2, Neck, Head,
		Shoulder, Arm, ForeArm, Hand,
		RightShoulder, RightArm, RightForeArm, RightHand,
		UpLeg, Leg, Foot, ToeBase,
		RightUpLeg, RightLeg, RightFoot, RightToeBase
	};
	/** The joint at the other end of each bone. Those without one keep their length. */
	constexpr int32 Ends[FSkinMap::Count] = {INDEX_NONE, INDEX_NONE, INDEX_NONE, INDEX_NONE, Head, INDEX_NONE,
		Arm, ForeArm, Hand, INDEX_NONE, RightArm, RightForeArm, RightHand, INDEX_NONE,
		Leg, Foot, INDEX_NONE, INDEX_NONE, RightLeg, RightFoot, INDEX_NONE, INDEX_NONE};

	const TCHAR* const ModelPath = TEXT("/Game/Local/Player/Player");

	/** At rest the model faces +Y with its left at +X. Simulator axes: +X left, +Y up, +Z ahead. */
	FVector FromModel(const FVector& V) { return FVector(V.X, V.Z, V.Y); }
	/** The same rest pose turned to where the simulator's +Z points in the world. */
	const FQuat Upright(FVector::UpVector, UE_DOUBLE_HALF_PI);

	FVector Cross(const FVector& A, const FVector& B) { return FVector::CrossProduct(A, B); }

	FAxes Frame(const FVector& Along, const FVector& Face)
	{
		const FVector Y = Along.GetSafeNormal();
		FVector X = Cross(Y, Face);
		if (X.SizeSquared() < 0.0001)
		{
			X = Cross(Y, FVector(1., 0., 0.));
		}
		X.Normalize();
		return {X, Y, Cross(X, Y)};
	}

	struct FLiveAnimProxy : FAnimInstanceProxy
	{
		using FAnimInstanceProxy::FAnimInstanceProxy;

		virtual void PreUpdate(UAnimInstance* Instance, float Seconds) override
		{
			FAnimInstanceProxy::PreUpdate(Instance, Seconds);
			Bones = CastChecked<ULiveAnim>(Instance)->Bones;
		}

		virtual bool Evaluate(FPoseContext& Output) override
		{
			Output.ResetToRefPose();
			const FBoneContainer& Container = Output.Pose.GetBoneContainer();
			for (const FCompactPoseBoneIndex Bone : Output.Pose.ForEachBoneIndex())
			{
				const int32 Id = Container.MakeMeshPoseIndex(Bone).GetInt();
				if (Bones.IsValidIndex(Id))
				{
					Output.Pose[Bone] = Bones[Id];
				}
			}
			return true;
		}

		TArray<FTransform> Bones;
	};
}

const TCHAR* const FSkinMap::Names[Count] = {
	TEXT("Hips"), TEXT("Spine"), TEXT("Spine1"), TEXT("Spine2"), TEXT("Neck"), TEXT("Head"),
	TEXT("LeftShoulder"), TEXT("LeftArm"), TEXT("LeftForeArm"), TEXT("LeftHand"),
	TEXT("RightShoulder"), TEXT("RightArm"), TEXT("RightForeArm"), TEXT("RightHand"),
	TEXT("LeftUpLeg"), TEXT("LeftLeg"), TEXT("LeftFoot"), TEXT("LeftToeBase"),
	TEXT("RightUpLeg"), TEXT("RightLeg"), TEXT("RightFoot"), TEXT("RightToeBase")};

bool FSkinMap::Build(const USkeletalMesh& Mesh)
{
	const FReferenceSkeleton& Skeleton = Mesh.GetRefSkeleton();
	const int32 Total = Skeleton.GetNum();
	Local = Skeleton.GetRefBonePose();
	Parents.SetNum(Total);
	Global.SetNum(Total);
	TMap<FString, int32> Found;
	for (int32 I = 0; I < Total; ++I)
	{
		Parents[I] = Skeleton.GetParentIndex(I);
		Global[I] = Parents[I] < 0 ? Local[I] : Local[I] * Global[Parents[I]];
		// Mixamo puts "mixamorig", sometimes a number, and a separator in front.
		FString Name = Skeleton.GetBoneName(I).ToString();
		if (Name.StartsWith(TEXT("mixamorig")))
		{
			int32 At = 9;
			while (At < Name.Len() && FChar::IsDigit(Name[At]))
			{
				++At;
			}
			Name.RightChopInline(At + 1);
		}
		Found.Add(Name, I);
	}
	for (int32 B = 0; B < Count; ++B)
	{
		const int32* Id = Found.Find(Names[B]);
		if (!Id)
		{
			return false;
		}
		Ids[B] = *Id;
		Rests[B] = FromModel(Global[*Id].GetLocation()) / 100.;
	}
	for (int32 B = 0; B < Count; ++B)
	{
		Lengthwise[B] = FVector::ZeroVector;
		if (Ends[B] != INDEX_NONE)
		{
			const FVector Way = Global[Ids[B]].InverseTransformPosition(Global[Ids[Ends[B]]].GetLocation()).GetAbs();
			Lengthwise[B][Way.X > Way.Y ? (Way.X > Way.Z ? 0 : 2) : (Way.Y > Way.Z ? 1 : 2)] = 1.;
		}
	}
	Fingers.Reset();
	for (int32 Side = 0; Side < 2; ++Side)
	{
		for (const TCHAR* Finger : {TEXT("Index"), TEXT("Middle"), TEXT("Ring"), TEXT("Pinky")})
		{
			for (int32 K = 1; K <= 3; ++K)
			{
				const int32* Id = Found.Find(FString::Printf(TEXT("%sHand%s%d"), Side ? TEXT("Right") : TEXT("Left"), Finger, K));
				if (!Id)
				{
					return false;
				}
				// At rest the arms are spread and the palms face down.
				const FVector Axis = FVector(0., Side ? -1. : 1., 0.);
				Fingers.Add({*Id, Side, Global[*Id].GetRotation().UnrotateVector(Axis)});
			}
		}
	}
	// The model stands on the floor at rest. The ankle of a pose is 7 cm above the sole.
	Ankle = Rests[Foot].Y - 0.07;
	return Ankle > 0. && Ankle < 0.1 && Rests[Arm].X > 0.05 && Rests[RightArm].X < -0.05 && Rests[Head].Y > 1. && Rests[ToeBase].Z > Rests[Foot].Z;
}

FVector FSkinMap::Span(int32 Bone) const
{
	return Ends[Bone] == INDEX_NONE ? FVector::ZeroVector : Rests[Ends[Bone]] - Rests[Bone];
}

void FSkinMap::Solve(const FLivePose& P, FSkinBone (&Out)[Count]) const
{
	const auto Aim = [&](int32 Bone, const FVector& From, const FVector& To, const FVector& Face, const FVector& RestFace)
	{
		const FVector Rest = Span(Bone);
		Out[Bone].At = From;
		Out[Bone].Turn = (Frame(To - From, Face) * Frame(Rest, RestFace).Inverse()).ToQuat();
		Out[Bone].Stretch = FMath::Clamp((To - From).Size() / Rest.Size(), 0.8, 1.25);
	};
	const FVector Ahead(0., 0., 1.);
	const FAxes& Trunk = P.Axes[1];
	const FVector& Up = Trunk.Y;
	const FVector Top = P.At[1] + Up * 0.02;
	const FQuat Low = P.Axes[0].ToQuat();
	const FQuat High = Trunk.ToQuat();
	Out[Hips] = {P.At[0], Low};
	for (const int32 Bone : {Spine, Spine1})
	{
		const double U = (Rests[Bone].Y - Rests[Hips].Y) / (Rests[Spine2].Y - Rests[Hips].Y);
		Out[Bone] = {FMath::Lerp(P.At[0], Top, U), FQuat::Slerp(Low, High, U)};
	}
	Out[Spine2] = {Top, High};
	const FAxes& Face = P.Axes[3];
	const FVector Skull = P.At[3] - Face.Y * 0.105 - Face.Z * 0.012;
	const FVector Nape = FMath::Lerp(Top + Up * 0.150 - Trunk.Z * 0.03, Skull - Face.Y * 0.07, 0.4);
	Aim(Neck, Nape, Skull, Trunk.Z, Ahead);
	Out[Head] = {Skull, Face.ToQuat()};
	for (int32 Side = 0; Side < 2; ++Side)
	{
		const double Sign = 1. - 2. * Side;
		const int32 A = Side * (RightShoulder - Shoulder);
		const int32 L = Side * (RightUpLeg - UpLeg);
		const FVector Socket = P.At[4 + 3 * Side] + Up * 0.085;
		const FVector& Elbow = P.At[5 + 3 * Side];
		const FVector& Wrist = P.At[6 + 3 * Side];
		Aim(Shoulder + A, Top + Trunk.Turn(Rests[Shoulder + A] - Rests[Spine2]), Socket, Trunk.Z, Ahead);
		// The elbow bends in one plane. Its normal keeps the arm from twisting.
		FVector Hinge = Cross(Elbow - Socket, Wrist - Elbow);
		Hinge = Hinge.Size() > 0.004 ? Hinge.GetSafeNormal() : Up;
		if (FVector::DotProduct(Hinge, Up) * Sign < -0.98)
		{
			Hinge = -Hinge;
		}
		const FVector Back(0., 0., -Sign);
		Aim(Arm + A, Socket, Elbow, Cross(Hinge, Elbow - Socket), Back);
		Aim(ForeArm + A, Elbow, Wrist, Cross(Hinge, Wrist - Elbow), Back);
		FQuat Relaxed = Out[ForeArm + A].Turn;
		if (P.Palms[Side] > 0.)
		{
			// A hand on the ground lies flat, fingers ahead.
			const FVector Forward((Wrist - Elbow) * FVector(1., 0., 1.));
			if (Forward.SizeSquared() > 0.001)
			{
				const FVector Across = Forward.GetSafeNormal() * Sign;
				const FVector Above(0., 1., 0.);
				Relaxed = FQuat::Slerp(Relaxed, FAxes{Across, Above, Cross(Across, Above)}.ToQuat(), P.Palms[Side]);
			}
		}
		Out[Hand + A] = {Wrist, Relaxed};

		const FAxes& Boot = P.Axes[12 + 3 * Side];
		const FVector& Hip = P.At[10 + 3 * Side];
		const FVector& Knee = P.At[11 + 3 * Side];
		const FVector Joint = P.At[12 + 3 * Side] + Boot.Y * Ankle;
		const FVector Bend = Knee - (Hip + Joint) * 0.5;
		const FVector Front = Bend.Size() > 0.02 ? Bend.GetSafeNormal() : P.Axes[10 + 3 * Side].Z;
		Aim(UpLeg + L, Hip, Knee, Front, Ahead);
		Aim(Leg + L, Knee, Joint, Front, Ahead);
		Out[Foot + L] = {Joint, Boot.ToQuat()};
		Out[ToeBase + L] = {Joint + Boot.Turn(Rests[ToeBase + L] - Rests[Foot + L]), Out[Foot + L].Turn};
	}
}

void FSkinMap::Apply(const FLivePose& Pose, FVector& Home, TArray<FTransform>& Out) const
{
	FSkinBone Solved[Count];
	Solve(Pose, Solved);
	Home = Pose.At[0] * FVector(1., 0., 1.);
	Out = Local;
	for (const FFinger& Finger : Fingers)
	{
		// Closed a little. A hand that carries weight opens.
		const double Curl = FMath::Lerp(0.32, 0.15, Pose.Palms[Finger.Side]);
		Out[Finger.Id].SetRotation(Out[Finger.Id].GetRotation() * FQuat(Finger.Axis, Curl));
	}
	TArray<FTransform, TInlineAllocator<96>> Placed;
	Placed.SetNum(Local.Num());
	TArray<int32, TInlineAllocator<96>> Driven;
	Driven.Init(INDEX_NONE, Local.Num());
	for (int32 B = 0; B < Count; ++B)
	{
		Driven[Ids[B]] = B;
	}
	for (int32 I = 0; I < Local.Num(); ++I)
	{
		const FTransform Parent = Parents[I] < 0 ? FTransform::Identity : Placed[Parents[I]];
		if (Driven[I] == INDEX_NONE)
		{
			Placed[I] = Out[I] * Parent;
			continue;
		}
		const int32 B = Driven[I];
		const FSkinBone& Bone = Solved[B];
		Placed[I] = FTransform(FootBallCoords::Rotation(Bone.Turn) * Upright * Global[I].GetRotation(),
			FootBallCoords::Position(Bone.At - Home),
			Global[I].GetScale3D() * (FVector::OneVector + Lengthwise[B] * (Bone.Stretch - 1.)));
		Out[I] = Placed[I].GetRelativeTransform(Parent);
	}
}

FAnimInstanceProxy* ULiveAnim::CreateAnimInstanceProxy()
{
	return new FLiveAnimProxy(this);
}

ACharacterSkin::ACharacterSkin()
{
	PrimaryActorTick.bCanEverTick = false;
	Body = CreateDefaultSubobject<USkeletalMeshComponent>(TEXT("Body"));
	RootComponent = Body;
	// Show moves the bones itself, in the same moment as the ball.
	Body->PrimaryComponentTick.bStartWithTickEnabled = false;
	Body->VisibilityBasedAnimTickOption = EVisibilityBasedAnimTickOption::AlwaysTickPoseAndRefreshBones;
	Body->bComponentUseFixedSkelBounds = true;
	Body->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Body->SetGenerateOverlapEvents(false);
}

USkeletalMesh* ACharacterSkin::Model()
{
	if (FParse::Param(FCommandLine::Get(), TEXT("Simple")) || !FPackageName::DoesPackageExist(ModelPath))
	{
		return nullptr;
	}
	USkeletalMesh* Mesh = LoadObject<USkeletalMesh>(nullptr, ModelPath);
	FSkinMap Test;
	return Mesh && Test.Build(*Mesh) ? Mesh : nullptr;
}

void ACharacterSkin::Paint(const TCHAR* Part, const FLinearColor& Color, double Roughness)
{
	const int32 Slot = Body->GetMaterialIndex(Part);
	if (Slot == INDEX_NONE)
	{
		return;
	}
	// Everybody in the same colour shares one material.
	static TMap<FString, TWeakObjectPtr<UMaterialInstanceDynamic>> Made;
	TWeakObjectPtr<UMaterialInstanceDynamic>& Cloth = Made.FindOrAdd(FString(Part) + Color.ToString());
	if (!Cloth.IsValid())
	{
		Cloth = UMaterialInstanceDynamic::Create(Body->GetMaterial(Slot), GetTransientPackage());
		Cloth->SetVectorParameterValue(TEXT("Color"), Color);
		Cloth->SetScalarParameterValue(TEXT("Roughness"), Roughness);
	}
	Body->SetMaterial(Slot, Cloth.Get());
}

void ACharacterSkin::Dress(USkeletalMesh& Mesh, bool bBlue, bool bKeeper, int32 Number)
{
	using FootBallShapes::Hex;
	Map.Build(Mesh);
	Body->SetSkeletalMesh(&Mesh);
	Body->SetAnimInstanceClass(ULiveAnim::StaticClass());
	const FLinearColor Shirt = bKeeper ? Hex(bBlue ? TEXT("e8c21f") : TEXT("37b36b"))
		: Hex(bBlue ? TEXT("2f6fe4") : TEXT("ec4a1c"));
	Paint(TEXT("Shirt"), Shirt, 0.75);
	Paint(TEXT("Shorts"), Hex(bBlue ? TEXT("16233c") : TEXT("f4f1e8")), 0.8);
	Paint(TEXT("Socks"), bBlue ? Hex(TEXT("f4f1e8")) : Shirt, 0.9);
	Paint(TEXT("Shoes"), Hex(Number % 3 ? TEXT("1b1f29") : TEXT("e9e9e4")), 0.5);
	const TCHAR* Skins[] = {TEXT("ffffff"), TEXT("e6c4ae"), TEXT("b98c74"), TEXT("8d654f"), TEXT("f4e2d6"), TEXT("d3a88f")};
	const TCHAR* Hairs[] = {TEXT("ffffff"), TEXT("6b5a50"), TEXT("3a332f"), TEXT("c9a67a"), TEXT("8a5f40")};
	Paint(TEXT("Body"), Hex(Skins[(Number * 5 + int32(bBlue) * 2) % UE_ARRAY_COUNT(Skins)]), 0.6);
	Paint(TEXT("Hair"), Hex(Hairs[(Number * 3 + int32(bBlue)) % UE_ARRAY_COUNT(Hairs)]), 0.7);
}

void ACharacterSkin::Show(const FLivePose& Pose)
{
	ULiveAnim* Anim = CastChecked<ULiveAnim>(Body->GetAnimInstance());
	FVector Home;
	Map.Apply(Pose, Home, Anim->Bones);
	Body->SetWorldLocation(FootBallCoords::Position(Home));
	Body->TickAnimation(0.f, false);
	Body->RefreshBoneTransforms();
}
