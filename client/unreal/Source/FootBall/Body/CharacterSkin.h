#pragma once

#include "Animation/AnimInstance.h"
#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "CharacterSkin.generated.h"

struct FLivePose;
class USkeletalMesh;
class USkeletalMeshComponent;
class UTexture;

/** One bone of the model on a live pose, in simulator axes and metres. */
struct FSkinBone
{
	FVector At = FVector::ZeroVector;
	/** From how the bone stands at rest in the model (+X left, +Y up, +Z ahead). */
	FQuat Turn = FQuat::Identity;
	/** Lengthens the bone to the next joint. */
	double Stretch = 1.;
};

/**
 * Lays the character model over a live pose. The pose decides where every joint
 * is; this only turns and stretches the skin.
 */
class FSkinMap
{
public:
	static constexpr int32 Count = 22;
	static const TCHAR* const Names[Count];

	/** False when the model lacks a bone. */
	bool Build(const USkeletalMesh& Mesh);
	/** The driven bones in the order of Names. */
	void Solve(const FLivePose& Pose, FSkinBone (&Out)[Count]) const;
	/** Transforms to the parent for every bone of the model, which stands at Home on the grass. */
	void Apply(const FLivePose& Pose, FVector& Home, TArray<FTransform>& Out) const;
	/** Rest position of a driven bone in the model, in metres. */
	const FVector& Rest(int32 Bone) const { return Rests[Bone]; }
	/** From a driven bone to the joint at its other end, at rest. */
	FVector Span(int32 Bone) const;
	int32 Index(int32 Bone) const { return Ids[Bone]; }

	/**
	 * How far the model's ankle sits above the one of the pose. Godot uses 0.03 for every
	 * model, which sinks the soles of this one 2 cm into the grass. Build measures it.
	 */
	double Ankle = 0.03;

private:
	FVector Rests[Count];
	int32 Ids[Count];
	/** Which way the front of upper arm and forearm looks at rest, for each side. */
	FVector Fronts[2][2];
	/** The arms of the model hang at rest and their elbows are bent a little. */
	bool bBent = false;
	/** The axis of each driven bone that points along it. */
	FVector Lengthwise[Count];
	TArray<int32> Parents;
	TArray<FTransform> Local;
	TArray<FTransform> Global;
	struct FFinger
	{
		int32 Id;
		int32 Side;
		/** The axis that closes the hand, in the finger's own axes. */
		FVector Axis;
	};
	TArray<FFinger> Fingers;
};

/** Hands the solved bones to the engine. Recorded clips and Control Rig join here later. */
UCLASS(Transient, NotBlueprintable)
class ULiveAnim : public UAnimInstance
{
	GENERATED_BODY()

public:
	TArray<FTransform> Bones;

protected:
	virtual FAnimInstanceProxy* CreateAnimInstanceProxy() override;
};

/** A player wearing the character model that tools/import_mannequin.ps1, import_kellan.ps1 or import_player.ps1 brought in. */
UCLASS(NotPlaceable)
class ACharacterSkin : public AActor
{
	GENERATED_BODY()

public:
	ACharacterSkin();
	/**
	 * The local model, or null when there is none, it does not fit or -Simple is given. The faceless
	 * mannequin comes first, then Kellan, then the one that Godot has too. -Kellan and -OldModel,
	 * or From, leave out those before.
	 */
	enum class EModel : uint8 { Mannequin, Kellan, Old };
	static USkeletalMesh* Model(EModel From = EModel::Mannequin);
	/** Digits: the numbers 0 to 9 side by side, white on black, for the shirts. */
	void Dress(USkeletalMesh& Mesh, bool bBlue, bool bKeeper, int32 Number, UTexture* Digits = nullptr);
	void Show(const FLivePose& Pose);
	USkeletalMeshComponent& Mesh() const { return *Body; }
	const FSkinMap& Bones() const { return Map; }

private:
	void Paint(const TCHAR* Part, const FLinearColor& Color, double Roughness, const FLinearColor& Hair = FLinearColor::White);
	/** Cloth with trimmings, and on the shirt a number. Kind: 0 shirt, 1 shorts, 2 socks, 3 shoes. */
	void Sew(int32 Kind, const FLinearColor& Color, const FLinearColor& Trim, double Roughness, int32 Number = 0,
		const FLinearColor& Ink = FLinearColor::White, UTexture* Digits = nullptr);

	UPROPERTY()
	TObjectPtr<USkeletalMeshComponent> Body;
	FSkinMap Map;
	/** The kit tells how far each point is from its hems, and has folds of its own. */
	bool bTailored = false;
};
