#include "Pitch/Shapes.h"

#include "CanvasItem.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/Canvas.h"
#include "Engine/Font.h"
#include "Engine/StaticMesh.h"
#include "Engine/TextureRenderTarget2D.h"
#include "EngineFontServices.h"
#include "GenerateMips.h"
#include "RenderGraphBuilder.h"
#include "RenderingThread.h"
#include "TextureResource.h"
#include "GameFramework/Actor.h"
#include "Kismet/KismetRenderingLibrary.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "ProceduralMeshComponent.h"
#include "UObject/Package.h"

UStaticMesh* FootBallShapes::Sphere()
{
	return LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Sphere.Sphere"));
}

UStaticMesh* FootBallShapes::Cylinder()
{
	return LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cylinder.Cylinder"));
}

UStaticMesh* FootBallShapes::Plane()
{
	return LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Plane.Plane"));
}

UMaterialInterface* FootBallShapes::Paint(const FLinearColor& Color)
{
	static TMap<FString, TWeakObjectPtr<UMaterialInstanceDynamic>> Made;
	TWeakObjectPtr<UMaterialInstanceDynamic>& Paint = Made.FindOrAdd(Color.ToString());
	if (!Paint.IsValid())
	{
		UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr,
			TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"));
		Paint = UMaterialInstanceDynamic::Create(Base, GetTransientPackage());
		Paint->SetVectorParameterValue(TEXT("Color"), Color);
	}
	return Paint.Get();
}

UStaticMeshComponent* FootBallShapes::Add(AActor& Owner, UStaticMesh* Mesh, const FLinearColor& Color, bool bShadow)
{
	UStaticMeshComponent* Part = NewObject<UStaticMeshComponent>(&Owner);
	Part->SetMobility(EComponentMobility::Movable);
	Part->SetStaticMesh(Mesh);
	Part->SetMaterial(0, Paint(Color));
	Part->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Part->SetGenerateOverlapEvents(false);
	Part->SetCastShadow(bShadow);
	// Everything is placed in the world. Parents only keep the parts together.
	Part->SetUsingAbsoluteLocation(true);
	Part->SetUsingAbsoluteRotation(true);
	Part->SetUsingAbsoluteScale(true);
	Part->SetupAttachment(Owner.GetRootComponent());
	Part->RegisterComponent();
	Owner.AddInstanceComponent(Part);
	return Part;
}

UProceduralMeshComponent* FootBallShapes::Ring(AActor& Owner, double Inner, double Outer, const FLinearColor& Color)
{
	constexpr int32 Count = 48;
	TArray<FVector> Points, Normals;
	TArray<int32> Triangles;
	for (int32 I = 0; I < Count; ++I)
	{
		double Sin, Cos;
		FMath::SinCos(&Sin, &Cos, 2. * UE_DOUBLE_PI * I / Count);
		Points.Append({FVector(Cos, Sin, 0.) * Inner * 100., FVector(Cos, Sin, 0.) * Outer * 100.});
		Normals.Append({FVector::UpVector, FVector::UpVector});
		const int32 A = I * 2, B = (I + 1) % Count * 2;
		Triangles.Append({A, B, A + 1, A + 1, B, B + 1});
	}
	UProceduralMeshComponent* Part = NewObject<UProceduralMeshComponent>(&Owner);
	Part->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Part->SetCastShadow(false);
	Part->SetupAttachment(Owner.GetRootComponent());
	Part->RegisterComponent();
	Owner.AddInstanceComponent(Part);
	Part->CreateMeshSection(0, Points, Triangles, Normals, {}, {}, {}, false);
	Part->SetMaterial(0, Paint(Color));
	return Part;
}

FLinearColor FootBallShapes::Hex(const TCHAR* Code)
{
	return FLinearColor(FColor::FromHex(Code));
}

UMaterialInterface* FootBallShapes::Look(const TCHAR* Name)
{
	return LoadObject<UMaterialInterface>(nullptr, *FString::Printf(TEXT("/Game/Look/%s.%s"), Name, Name));
}

UTextureRenderTarget2D* FootBallShapes::Print(UObject& World, TConstArrayView<FLabel> Labels, const FIntPoint& Size, int32 FontSize)
{
	UTextureRenderTarget2D* Picture = UKismetRenderingLibrary::CreateRenderTarget2D(&World, Size.X, Size.Y, RTF_RGBA8_SRGB, FLinearColor::Black, true);
	UCanvas* Canvas = nullptr;
	FVector2D Whole;
	FDrawToRenderTargetContext Context;
	UKismetRenderingLibrary::BeginDrawCanvasToRenderTarget(&World, Picture, Canvas, Whole, Context);
	// Canvas text needs a font asset. This one comes with the engine.
	UFont* Font = LoadObject<UFont>(nullptr, TEXT("/Engine/EngineFonts/Roboto.Roboto"));
	if (Canvas && Font)
	{
		const double Width = double(Size.X) / Labels.Num();
		for (int32 I = 0; I < Labels.Num(); ++I)
		{
			FCanvasTileItem Field(FVector2D(I * Width, 0.), FVector2D(Width + 1., Size.Y), Labels[I].Back);
			Canvas->DrawItem(Field);
			FCanvasTextItem Word(FVector2D((I + 0.5) * Width, Size.Y * 0.5), FText::FromString(Labels[I].Text),
				FSlateFontInfo(Font, FontSize, TEXT("Bold")), Labels[I].Ink);
			Word.bCentreX = Word.bCentreY = true;
			Canvas->DrawItem(Word);
		}
	}
	// Letters drawn for the first time have to reach the card before the picture does.
	FEngineFontServices::Get().UpdateCache();
	UKismetRenderingLibrary::EndDrawCanvasToRenderTarget(&World, Context);
	// The engine fills the smaller versions, which are seen from further away, only when it clears the picture.
	if (FTextureRenderTargetResource* Resource = Picture->GameThread_GetRenderTargetResource())
	{
		ENQUEUE_RENDER_COMMAND(FootBallPrint)([Resource](FRHICommandListImmediate& Commands)
		{
			FRHITexture* Texture = Resource->GetRenderTargetTexture();
			if (!Texture || Texture->GetNumMips() < 2)
			{
				return;
			}
			FRDGBuilder Graph(Commands);
			FGenerateMips::Execute(Graph, GMaxRHIFeatureLevel, Graph.RegisterExternalTexture(CreateRenderTarget(Texture, TEXT("FootBallPrint"))));
			Graph.Execute();
		});
	}
	return Picture;
}
